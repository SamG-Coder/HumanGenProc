//! Optional original Blender guide banks. Apply only after loading the selected
//! assembly pose. Dormant entries remain untouched unless explicitly activated.
use super::{Assembly, Hair, SKIN};
use sha2::{Digest, Sha256};

#[path = "../../../tools/groom/groom.rs"]
mod groom;

const PIN: &str = "8c252fe1c83dbca6939a6792a23b1ee7bc3e682c43e7b1bcfa4e59a70dd1ce4a";
pub const SIZE: usize = 861_576;
const BANKS: [(&str, usize, f32); 3] = [
    ("Cheeks", 3067, 70.),
    ("Jaw and chin", 2636, 86.),
    ("Upper lip", 280, 80.),
];

fn decode(bytes: &[u8]) -> Result<Vec<groom::Pool>, String> {
    if bytes.len() != SIZE || format!("{:x}", Sha256::digest(bytes)) != PIN {
        return Err("Unexpected beard guide pack".into());
    }
    // The fingerprint pins both the byte counts and exact Blender layout.
    let mut words = bytes
        .chunks_exact(4)
        .map(|w| u32::from_le_bytes(w.try_into().unwrap()));
    let mut result = Vec::with_capacity(BANKS.len());
    for (_, n, _) in BANKS {
        if words.next() != Some(n as u32) || words.next() != Some(7) {
            return Err("Unexpected beard pool size".into());
        }
        let mut anchors = vec![[0; 3]; n];
        for axis in 0..3 {
            for anchor in &mut anchors {
                anchor[axis] = words.next().ok_or("Missing beard anchor")?;
            }
        }
        let mut scalar = || f32::from_bits(words.next().expect("pinned guide section"));
        result.push(groom::Pool {
            anchors,
            weights: (0..n).map(|_| std::array::from_fn(|_| scalar())).collect(),
            rank: (0..n).map(|_| scalar()).collect(),
            maturity: (0..n).map(|_| scalar()).collect(),
            points: 7,
            local: (0..n * 7)
                .map(|_| std::array::from_fn(|_| scalar()))
                .collect(),
            radius: (0..n * 7).map(|_| scalar()).collect(),
        });
    }
    if words.next().is_some() {
        return Err("Unused beard pool bytes".into());
    }
    Ok(result)
}

/// Fill all three dormant beard banks at 100% amount and their saved coarse settings.
pub fn activate(body: &mut Assembly, bytes: &[u8]) -> Result<(), String> {
    activate_guides(&body.meshes, &mut body.hair, bytes)
}

/// The editor activates only its working guides, keeping the original
/// dormant banks and their backing allocations untouched.
pub(super) fn activate_guides(
    meshes: &[super::Mesh],
    guides: &mut [Hair],
    bytes: &[u8],
) -> Result<(), String> {
    let pools = decode(bytes)?;
    let skin = meshes
        .iter()
        .find(|m| m.name == SKIN)
        .ok_or("Missing skin surface")?;
    // Canonical axes are a proper rotation, so the cross products retain handedness.
    let mm: Vec<_> = skin.vertices.iter().map(|p| p.map(|x| x * 1000.)).collect();
    let mut staged = Vec::with_capacity(BANKS.len());
    for ((name, count, coarse), pool) in BANKS.into_iter().zip(pools) {
        let index = guides
            .iter()
            .position(|h| h.name == name)
            .ok_or_else(|| format!("Missing beard region {name}"))?;
        let original = &guides[index];
        if original.points != pool.points
            || !original.positions.is_empty()
            || !original.radii.is_empty()
            || !original.anchors.is_empty()
            || !original.weights.is_empty()
        {
            return Err(format!("Expected dormant source bank for {name}"));
        }
        let curves = pool.evaluate(
            &mm,
            groom::Settings {
                amount: 100.,
                coarse,
                length: 1.,
                diameter: 1.,
            },
        )?;
        if curves.ids.into_iter().ne(0..count) {
            return Err(format!("Incomplete source bank for {name}"));
        }
        staged.push((
            index,
            Hair {
                name: name.into(),
                points: pool.points,
                positions: curves
                    .positions
                    .into_iter()
                    .map(|p| p.map(|x| x / 1000.))
                    .collect(),
                radii: curves.radii.into_iter().map(|r| r / 1000.).collect(),
                anchors: pool.anchors,
                weights: pool.weights,
            },
        ));
    }
    for (index, bank) in staged {
        guides[index] = bank;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_truncated_and_wrong_payload() {
        assert!(decode(&[]).is_err());
        assert!(decode(&vec![0; SIZE]).is_err());
    }

    #[test]
    #[ignore = "requires original private assembly and extracted beard banks"]
    fn attached_banks_preserve_original_arc_lengths() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let manifest = std::fs::read_to_string(root.join("assembly/manifest.json")).unwrap();
        let data = std::fs::File::open(root.join("assembly/data.bin")).unwrap();
        let mut body = crate::load_reader(&manifest, data).unwrap();
        let bytes = std::fs::read(root.join("beard/guides.bin")).unwrap();
        activate(&mut body, &bytes).unwrap();
        assert!(activate(&mut body, &bytes).is_err());
        let skin = &body
            .meshes
            .iter()
            .find(|m| m.name == SKIN)
            .unwrap()
            .vertices;
        for ((name, n, _), source_mean) in
            BANKS.into_iter().zip([2.74869027, 3.73917167, 3.41954722])
        {
            let b = body.hair.iter().find(|h| h.name == name).unwrap();
            assert_eq!(b.positions.len(), n * 7);
            assert_eq!(b.radii.len(), n * 7);
            let mut sum = 0.;
            for (i, guide) in b.positions.chunks_exact(7).enumerate() {
                for axis in 0..3 {
                    let root = (0..3)
                        .map(|j| skin[b.anchors[i][j] as usize][axis] * b.weights[i][j])
                        .sum::<f32>();
                    assert!((root - guide[0][axis]).abs() < 1e-6);
                }
                for pair in guide.windows(2) {
                    sum += (0..3)
                        .map(|j| f64::from(pair[1][j] - pair[0][j]).powi(2))
                        .sum::<f64>()
                        .sqrt()
                        * 1000.;
                }
            }
            assert!((sum / n as f64 - source_mean).abs() < 0.0001);
        }
    }
}
