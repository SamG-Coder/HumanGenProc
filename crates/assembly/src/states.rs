//! Whole-body snapshots. Partial mesh streams replace positions on the frozen base,
//! so two files must never be overlaid on the same imported assembly.

use super::{Assembly, SKIN, triplet};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    meshes: Vec<usize>,
    bytes: usize,
    sha256: String,
}

fn table() -> &'static BTreeMap<&'static str, Entry> {
    static TABLE: OnceLock<BTreeMap<&str, Entry>> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("states.json")).expect("invalid embedded state table")
    })
}

/// Return only keys backed by reviewed, pinned captures.
pub fn keys() -> Vec<&'static str> {
    table().keys().copied().collect()
}

/// Expected transport size for discovering locally installed captures.
pub fn state_bytes(key: &str) -> Option<u64> {
    table().get(key).map(|entry| entry.bytes as u64)
}

/// On any error the input is unchanged. Import a fresh base to switch states.
pub fn apply(body: &mut Assembly, key: &str, bytes: &[u8]) -> Result<(), String> {
    let (&key, entry) = table().get_key_value(key).ok_or("Unknown assembly state")?;
    replace(body, key, entry, bytes)
}

pub(crate) fn changed(key: &str) -> Option<&'static [usize]> {
    table().get(key).map(|e| e.meshes.as_slice())
}

fn replace(
    body: &mut Assembly,
    key: &'static str,
    entry: &Entry,
    bytes: &[u8],
) -> Result<(), String> {
    if body.state_key.is_some() || body.quality_applied {
        return Err("A state requires a freshly loaded assembly".into());
    }
    if bytes.len() != entry.bytes || format!("{:x}", Sha256::digest(bytes)) != entry.sha256 {
        return Err("Unrecognised state payload".into());
    }
    if !entry.meshes.windows(2).all(|w| w[0] < w[1]) {
        return Err("Out-of-order state mesh IDs".into());
    }
    // All allocations and checks precede the first change to the visible assembly.
    let mut source = bytes;
    let mut read = |n: usize| -> Result<Vec<[f32; 3]>, String> {
        let (data, rest) = source
            .split_at_checked(n * 12)
            .ok_or("Incomplete position stream")?;
        source = rest;
        let points: Vec<_> = data
            .chunks_exact(12)
            .map(|b| triplet(b.try_into().unwrap()).map(f32::from_bits))
            .collect();
        if !points.iter().flatten().all(|x| x.abs() < 5.) {
            return Err("Invalid state coordinate".into());
        }
        Ok(points)
    };
    let mut replacements = Vec::with_capacity(entry.meshes.len());
    for &index in &entry.meshes {
        let mesh = body.meshes.get(index).ok_or("Missing state mesh")?;
        replacements.push(read(mesh.vertices.len())?);
    }
    let sk = body
        .meshes
        .iter()
        .position(|m| m.name == SKIN)
        .ok_or("Missing skin surface")?;
    let skin = match entry.meshes.binary_search(&sk) {
        Ok(i) => &replacements[i],
        Err(_) => &body.meshes[sk].vertices,
    };
    let mut groom = Vec::with_capacity(body.hair.len());
    for region in &body.hair {
        let positions = read(region.positions.len())?;
        if region.points < 2
            || region.anchors.len() != region.weights.len()
            || region.anchors.len().checked_mul(region.points) != Some(positions.len())
        {
            return Err("Unexpected hair layout".into());
        }
        for (i, (&ids, w)) in region.anchors.iter().zip(&region.weights).enumerate() {
            let root = positions[i * region.points];
            let mut delta = root.map(f64::from);
            for (id, &weight) in ids.into_iter().zip(w) {
                let v = skin.get(id as usize).ok_or("Invalid guide anchor")?;
                for axis in 0..3 {
                    delta[axis] -= f64::from(weight) * f64::from(v[axis]);
                }
            }
            let error2 = delta.iter().map(|x| x * x).sum::<f64>();
            if !error2.is_finite() || error2 > 1e-12 {
                return Err(format!(
                    "{} strand {i} exceeds 1 micron root tolerance",
                    region.name
                ));
            }
        }
        groom.push(positions);
    }
    if !source.is_empty() {
        return Err("Trailing state positions".into());
    }
    for (&i, vertices) in entry.meshes.iter().zip(replacements) {
        body.meshes[i].vertices = vertices;
    }
    for (region, positions) in body.hair.iter_mut().zip(groom) {
        region.positions = positions;
    }
    body.state_key = Some(key);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires private assembly and states"]
    fn pinned_states() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let m = std::fs::read_to_string(dir.join("assembly/manifest.json")).unwrap();
        for key in keys() {
            let mut body = crate::load_reader(
                &m,
                std::fs::File::open(dir.join("assembly/data.bin")).unwrap(),
            )
            .unwrap();
            let data = std::fs::read(dir.join(format!("{key}.bin"))).unwrap();
            apply(&mut body, key, &data).unwrap();
            assert!(apply(&mut body, key, &data).is_err());
            println!("{key} verified");
        }
    }

    #[test]
    fn state_table_integrity() {
        assert!(!keys().is_empty());
        for (key, e) in table() {
            assert!(key.split_once('/').is_some());
            assert!(e.sha256.len() == 64 && e.sha256.bytes().all(|v| v.is_ascii_hexdigit()));
            assert!(e.bytes >= 1_433_542 * 12 && e.bytes <= (6_730_790 + 1_433_542) * 12);
            assert!(e.meshes.iter().all(|&i| i < 2164));
            assert!(e.meshes.windows(2).all(|w| w[0] < w[1]));
        }
    }

    #[test]
    fn detached_payload_is_atomic_and_valid_state_is_single_use() {
        let mut body = Assembly {
            skin_attributes: None,
            meshes: vec![crate::Mesh {
                normals: vec![],
                original_vertices: 3,
                original_triangles: 1,
                original_slots: 1,
                name: SKIN.into(),
                layer: "Skin".into(),
                vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 0., 1.]],
                triangles: vec![[0, 1, 2]],
                polygon_indices: vec![0],
                material_slots: vec![0],
                materials: vec![Some("skin".into())],
            }],
            hair: vec![crate::Hair {
                name: "guide".into(),
                points: 2,
                positions: vec![[0., 0., 0.], [0., 0.01, 0.]],
                radii: vec![0.0001; 2],
                anchors: vec![[0, 1, 2]],
                weights: vec![[1., 0., 0.]],
            }],
            state_key: None,
            quality_applied: false,
            tissue_attributes: None,
            render_tissue_attributes: None,
        };
        let make = |root: f32| {
            let bytes: Vec<_> = [
                0., 1., 0., 1., 1., 0., 0., 1., 1., 0., root, 0., 0., 1.01, 0.,
            ]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
            (
                Entry {
                    meshes: vec![0],
                    bytes: bytes.len(),
                    sha256: format!("{:x}", Sha256::digest(&bytes)),
                },
                bytes,
            )
        };
        let (bad, payload) = make(0.99);
        assert!(
            replace(&mut body, "test", &bad, &payload)
                .unwrap_err()
                .contains("root tolerance")
        );
        assert_eq!(body.meshes[0].vertices[0], [0.; 3]);
        assert_eq!(body.hair[0].positions[0], [0.; 3]);
        let (good, payload) = make(1.);
        assert!(replace(&mut body, "test", &bad, &payload).is_err());
        replace(&mut body, "test", &good, &payload).unwrap();
        assert_eq!(body.hair[0].positions[0], [0., 1., 0.]);
        assert!(replace(&mut body, "test", &good, &payload).is_err());
    }
}
