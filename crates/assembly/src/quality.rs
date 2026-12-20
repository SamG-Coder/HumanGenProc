//! Supplement the pinned study with Blender's render-resolution meshes.
//! Call after choosing one body state. A moved mesh is never replaced with
//! its resting surface. Without a measured pose capture it keeps base detail.

use super::{Assembly, MANIFEST_SHA256, MeshEntry, SOURCE, Streams, states, triplet};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::Read;

const PIN: &str = "6d0e0d009800787c6d808f80dd470d1eb17a773ffae17541c8e96198f36e7eb5";
pub const SURFACES: usize = 457;

#[derive(Deserialize)]
struct Manifest {
    version: u32,
    source_sha256: String,
    base_manifest_sha256: String,
    data_sha256: String,
    meshes: Vec<Surface>,
}

#[derive(Deserialize)]
struct Surface {
    index: usize,
    #[serde(flatten)]
    entry: MeshEntry,
}

fn pose_pin(key: &str) -> Option<(usize, &'static str)> {
    match key {
        "eyes/converge" => Some((
            1263640,
            "8fecb9725181ecc3812955e4194e88cfbea25c477e7365ddd3a5e9cb83999a6b",
        )),
        "eyes/left" => Some((
            1264160,
            "7fa9123a0a7669cdd37a1e333cbae2b3b08bb9cdadf6ad4f1a6b947323f73d77",
        )),
        "eyes/right" => Some((
            1264232,
            "081e185a057dbd426a5322399997d11367597e1d19f0268da893a4349979cbb8",
        )),
        "eyes/up" => Some((
            5966272,
            "8dc70c682f2ab4ae2ee908d912554642a86b0cb794b5c5bde1f523633fb06e9f",
        )),
        "eyes/down" => Some((
            5967760,
            "d6e154f7ceadf88e119f80eb681777efa8bcf2ca5bc41fdb430133fe246b5776",
        )),
        "motion/1" => Some((
            165396144,
            "cd45daa070273b1c781da53871bcadd5c7edc322b015e4c6873e38dd809fe77d",
        )),
        "motion/18" => Some((
            165396616,
            "5d4ee096b3bd2c70df634cce68f93e623224c6230d012a7cfd44e79a0319897d",
        )),
        "motion/35" => Some((
            165395072,
            "44412445709d34bd1fd056ff235369a3899305207226b801d03dd0655d6d1d60",
        )),
        _ => None,
    }
}

pub fn pose_bytes(state: &str) -> Option<u64> {
    pose_pin(state).map(|(bytes, _)| bytes as u64)
}

/// Return the exact number upgraded. A count below SURFACES indicates
/// base-resolution geometry retained for a measured moving part.
pub fn apply(
    body: &mut Assembly,
    manifest: &str,
    data: &[u8],
    state: Option<&str>,
) -> Result<usize, String> {
    apply_reader(body, manifest, data, state)
}

pub fn apply_reader(
    body: &mut Assembly,
    manifest: &str,
    data: impl Read,
    state: Option<&str>,
) -> Result<usize, String> {
    import(body, manifest, data, state, None::<std::io::Empty>)
}

/// Read an additional stream of canonical positions and normals for the
/// exact subset of moved surfaces. Both input streams must verify before commit.
pub fn apply_posed_reader(
    body: &mut Assembly,
    manifest: &str,
    data: impl Read,
    state: &str,
    pose: impl Read,
) -> Result<usize, String> {
    import(body, manifest, data, Some(state), Some(pose))
}

fn stream<R: Read>(input: R) -> Streams<R> {
    Streams {
        input,
        offset: 0,
        digest: Sha256::new(),
        scratch: vec![0; 96 * 1024],
    }
}

fn finish(mut reader: Streams<impl Read>, hash: &str) -> Result<(), String> {
    if reader.input.read(&mut [0]).map_err(|e| e.to_string())? != 0
        || format!("{:x}", reader.digest.finalize()) != hash
    {
        return Err("Unexpected or corrupt surface payload".into());
    }
    Ok(())
}

fn validate_normals(normals: &[[f32; 3]]) -> Result<(), String> {
    // Blender emits eight zero-length normals in this snapshot. Keep those
    // as explicit missing samples rather than introducing a made-up direction.
    if normals
        .iter()
        .any(|v| *v != [0.; 3] && !(0.999..=1.001).contains(&v.iter().map(|x| x * x).sum::<f32>()))
    {
        return Err("Invalid surface normal".into());
    }
    Ok(())
}

/// Blender can change a quad's diagonal under deformation while preserving its
/// polygon ID. Each sparse record identifies the triangle row to replace.
fn retessellate(
    s: &mut Streams<impl Read>,
    bytes: usize,
    changed: &[usize],
    surfaces: &mut [(usize, super::Mesh)],
) -> Result<(), String> {
    let mut previous = None;
    while s.offset < bytes {
        let header = s.field(2, u32::from_le_bytes)?;
        let id = header[0] as usize;
        let count = header[1] as usize;
        if previous.is_some_and(|p| p >= id) || changed.binary_search(&id).is_err() {
            return Err("Unexpected tessellation target".into());
        }
        previous = Some(id);
        let position = surfaces
            .binary_search_by_key(&id, |p| p.0)
            .map_err(|_| "Missing tessellation target")?;
        let mesh = &mut surfaces[position].1;
        if count == 0 || count > mesh.triangles.len() || count > bytes.saturating_sub(s.offset) / 16
        {
            return Err("Invalid tessellation count".into());
        }
        let rows = s.field(count, |b: [u8; 16]| {
            let i = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
            let tri = triplet(b[4..].try_into().unwrap());
            (i, tri)
        })?;
        let mut last = None;
        for (i, tri) in rows {
            if last.is_some_and(|prev| prev >= i)
                || tri.iter().any(|&v| v as usize >= mesh.vertices.len())
            {
                return Err("Invalid tessellation row".into());
            }
            *mesh.triangles.get_mut(i).ok_or("Missing triangle")? = tri;
            last = Some(i);
        }
    }
    Ok(())
}

fn import(
    body: &mut Assembly,
    manifest: &str,
    data: impl Read,
    state: Option<&str>,
    pose: Option<impl Read>,
) -> Result<usize, String> {
    if body.quality_applied || body.state_key != state {
        return Err("Render detail requires a matching, unmodified base state".into());
    }
    if format!("{:x}", Sha256::digest(manifest.as_bytes())) != PIN {
        return Err("Unknown render manifest".into());
    }
    let m: Manifest = serde_json::from_str(manifest).map_err(|e| e.to_string())?;
    if m.version != 1
        || m.source_sha256 != SOURCE
        || m.base_manifest_sha256 != MANIFEST_SHA256
        || m.meshes.len() != SURFACES
        || !m.meshes.windows(2).all(|w| w[0].index < w[1].index)
    {
        return Err("Mismatched render inventory".into());
    }
    let changed = match state {
        Some(k) => states::changed(k).ok_or("Unknown render state")?,
        None => &[][..],
    };
    let mut supplemental = match pose {
        Some(reader) => Some((
            stream(reader),
            state.and_then(pose_pin).ok_or("Unknown pose capture")?,
        )),
        None => None,
    };
    let mut reader = stream(data);
    let mut replacements = Vec::with_capacity(SURFACES);
    for Surface { index, entry } in m.meshes {
        let base = body.meshes.get(index).ok_or("Missing base surface")?;
        if base.name != entry.name
            || base.layer != entry.layer
            || base.materials != entry.materials
            || !matches!(
                base.layer.split_whitespace().next(),
                Some("T04" | "T05" | "T08")
            )
        {
            return Err(format!("Mismatched base surface {}", entry.name));
        }
        let mut mesh = reader.mesh(entry)?;
        let count = mesh.vertices.len();
        mesh.normals = reader.field(count, |b| {
            let [x, y, z] = triplet(b).map(f32::from_bits);
            [x, z, -y]
        })?;
        validate_normals(&mesh.normals)?;
        if changed.binary_search(&index).is_ok() {
            let Some((s, _)) = supplemental.as_mut() else {
                continue;
            };
            mesh.vertices = s.field(count, |b| triplet(b).map(f32::from_bits))?;
            if !mesh.vertices.iter().flatten().all(|v| v.abs() < 5.) {
                return Err("Invalid posed positions".into());
            }
            mesh.normals = s.field(count, |b| triplet(b).map(f32::from_bits))?;
            validate_normals(&mesh.normals)?;
        }
        mesh.original_vertices = base.original_vertices;
        mesh.original_slots = base.original_slots;
        mesh.original_triangles = base.original_triangles;
        replacements.push((index, mesh));
    }
    finish(reader, &m.data_sha256)?;
    if let Some((mut s, (len, hash))) = supplemental {
        retessellate(&mut s, len, changed, &mut replacements)?;
        if s.offset != len {
            return Err("Incomplete render state".into());
        }
        finish(s, hash)?;
    }
    let n = replacements.len();
    for (i, mesh) in replacements {
        body.meshes[i] = mesh;
    }
    body.quality_applied = true;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normal_domain() {
        assert!(validate_normals(&[[0.; 3], [0., -1., 0.]]).is_ok());
        assert!(validate_normals(&[[1., 1., 1.]]).is_err());
        assert!(validate_normals(&[[f32::NAN, 0., 1.]]).is_err());
    }

    #[test]
    #[ignore = "requires private assembly and Blender render supplement"]
    fn render_samples() {
        use std::fs::{File, read_to_string};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let base = read_to_string(root.join("assembly/manifest.json")).unwrap();
        let m = read_to_string(root.join("quality_mesh/render.json")).unwrap();
        let mut body =
            crate::load_reader(&base, File::open(root.join("assembly/data.bin")).unwrap()).unwrap();
        assert!(apply(&mut body, &m, &[], Some("fat/25")).is_err());
        assert!(apply(&mut body, &m, &[], None).is_err());
        assert!(body.meshes.iter().all(|v| v.normals.is_empty()));
        let n = apply_reader(
            &mut body,
            &m,
            File::open(root.join("quality_mesh/render.bin")).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(n, SURFACES);
        assert_eq!(
            body.meshes.iter().map(|v| v.vertices.len()).sum::<usize>(),
            12_471_853
        );
        assert_eq!(
            body.meshes.iter().map(|v| v.triangles.len()).sum::<usize>(),
            24_886_457
        );
        assert_eq!(
            body.meshes
                .iter()
                .map(|v| v.material_slots.len())
                .sum::<usize>(),
            15_893_563
        );
        assert_eq!(
            body.meshes
                .iter()
                .flat_map(|v| &v.normals)
                .filter(|v| **v == [0.; 3])
                .count(),
            8
        );
        assert!(apply(&mut body, &m, &[], None).is_err());
    }

    #[test]
    #[ignore = "requires private assembly, state and render captures"]
    fn render_states() {
        use std::fs::{File, read_to_string};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let base = read_to_string(root.join("assembly/manifest.json")).unwrap();
        let m = read_to_string(root.join("quality_mesh/render.json")).unwrap();
        for key in states::keys()
            .into_iter()
            .filter(|k| pose_pin(k).is_some() || *k == "fat/18")
        {
            let mut body =
                crate::load_reader(&base, File::open(root.join("assembly/data.bin")).unwrap())
                    .unwrap();
            states::apply(
                &mut body,
                key,
                &std::fs::read(root.join(format!("{key}.bin"))).unwrap(),
            )
            .unwrap();
            let reader = File::open(root.join("quality_mesh/render.bin")).unwrap();
            let n = if pose_pin(key).is_some() {
                let posed = File::open(root.join(format!("render_states/{key}.bin"))).unwrap();
                apply_posed_reader(&mut body, &m, reader, key, posed).unwrap()
            } else {
                apply_reader(&mut body, &m, reader, Some(key)).unwrap()
            };
            assert_eq!(n, SURFACES);
            println!("{key}: {n} upgraded meshes");
        }
    }

    #[test]
    fn reject_invalid_diagonals() {
        let mut surfaces = [(
            7,
            super::super::Mesh {
                name: String::from("quad"),
                layer: String::from("test"),
                vertices: vec![[0.; 3]; 4],
                normals: vec![],
                original_vertices: 4,
                original_slots: 1,
                original_triangles: 2,
                triangles: vec![[0, 1, 2], [0, 2, 3]],
                polygon_indices: vec![0, 0],
                material_slots: vec![0],
                materials: vec![Some("surface".into())],
            },
        )];
        let patch = [7u32, 2, 0, 0, 1, 3, 1, 1, 2, 3];
        for (field, value) in [(0, 9), (1, 3), (2, 3), (5, 4), (6, 0)] {
            let mut bad = patch;
            bad[field] = value;
            let bytes: Vec<_> = bad.into_iter().flat_map(u32::to_le_bytes).collect();
            assert!(
                retessellate(&mut stream(&bytes[..]), bytes.len(), &[7], &mut surfaces).is_err()
            );
        }
        let bytes: Vec<_> = patch.into_iter().flat_map(u32::to_le_bytes).collect();
        retessellate(&mut stream(&bytes[..]), bytes.len(), &[7], &mut surfaces).unwrap();
        assert_eq!(surfaces[0].1.triangles, [[0, 1, 3], [1, 2, 3]]);
    }
}
