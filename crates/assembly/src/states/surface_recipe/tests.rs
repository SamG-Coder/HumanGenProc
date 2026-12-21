use super::*;
use crate::states::{Composition, Presets, RECIPE_MAGIC, SURFACE_RECIPE_MAGIC, guide_replay};
use std::path::Path;

#[test]
fn distinct_surface_pins_cover_every_non_rest_composition() {
    assert_ne!(SURFACE_RECIPE_MAGIC, RECIPE_MAGIC);
    assert_eq!(SURFACE_RECIPE_BYTES, 4_889_508);
    for (i, pin) in PINS.iter().enumerate() {
        let key = format!("fat/{}", 13 + i);
        let entry = &crate::states::table()[key.as_str()];
        assert_eq!(entry.meshes, PRESET_IDS);
        assert_eq!(entry.bytes, SURFACE_RECIPE_BYTES + 1_433_542 * 12);
        assert_eq!(pin.len(), 64);
        assert!(pin.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(*pin, entry.sha256);
        assert!(!PINS[..i].contains(pin));
    }
}

fn same_positions(actual: &[[f32; 3]], raw: &[u8]) {
    assert_eq!(actual.len() * 12, raw.len());
    assert!(
        actual
            .iter()
            .zip(raw.as_chunks::<12>().0)
            .all(|(v, &row)| v.map(f32::to_bits) == crate::triplet(row))
    );
}

fn check_rejection(presets: &mut Presets, recipe: &[u8]) {
    let surface = |bytes: &[u8]| Composition::Surface(bytes.to_vec());
    let key = "fat/13";
    presets
        .stage_composition(key, surface(recipe), &[])
        .unwrap();
    let mut damaged = recipe.to_vec();
    damaged[0] ^= 1;
    assert!(
        presets
            .stage_composition(key, Composition::Surface(damaged), &[])
            .is_err()
    );
    assert!(presets.scratch.state_key().is_none() && presets.rest.is_none());
    for wrong in ["", "eyes/down", "fat/12", "fat/013", "fat/14", "fat/33"] {
        assert!(
            presets
                .stage_composition(wrong, surface(recipe), &[])
                .is_err()
        );
    }
    assert!(
        presets
            .stage_composition(key, surface(&recipe[1..]), &[])
            .is_err()
    );
    let mut trailing = recipe.to_vec();
    trailing.push(0);
    assert!(
        presets
            .stage_composition(key, Composition::Surface(trailing), &[])
            .is_err()
    );
    assert!(
        presets
            .stage_composition(key, Composition::Generated(recipe.to_vec()), &[])
            .is_err()
    );
    assert!(
        presets
            .stage_composition(key, Composition::Captured(recipe.to_vec()), &[])
            .is_err()
    );
    assert!(
        presets
            .stage_composition(key, surface(recipe), &[1])
            .is_err()
    );

    let id = presets
        .scratch
        .hair
        .iter()
        .rposition(|bank| !bank.positions.is_empty())
        .unwrap();
    let original = presets.scratch.hair[id].positions[0];
    presets.scratch.hair[id].positions[0][0] += 0.001;
    let err = presets
        .stage_composition(key, surface(recipe), &[])
        .unwrap_err();
    assert!(err.contains("root tolerance"));
    assert!(presets.scratch.state_key().is_none() && presets.rest.is_none());
    presets.scratch.hair[id].positions[0] = original;
}

#[test]
#[ignore = "requires private assembly and the 20 pinned non-rest captures"]
fn surface_prefixes_restore_all_meshes_and_pose_the_supplied_groom() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let body = crate::load_reader(
        &std::fs::read_to_string(root.join("assembly/manifest.json")).unwrap(),
        std::fs::File::open(root.join("assembly/data.bin")).unwrap(),
    )
    .unwrap();
    let mut presets = Presets::capture(&body).unwrap();
    drop(body);
    let original_meshes: Vec<_> = PRESET_IDS
        .iter()
        .map(|&i| presets.scratch.meshes[i].vertices.clone())
        .collect();
    let rest = presets.scratch.hair.clone();
    let (base, rest_guides) = presets
        .stage_composition("", Composition::Captured(Vec::new()), &[])
        .unwrap();
    assert!(base.state_key().is_none());
    for (a, b) in rest_guides.iter().zip(&rest) {
        assert_eq!(a.positions, b.positions);
    }
    drop(rest_guides);
    let mut worst = 0.0_f32;
    let mut squared = 0.0_f64;
    let mut count = 0usize;
    for percent in 13..=32 {
        let key = format!("fat/{percent}");
        let capture = std::fs::read(root.join(format!("{key}.bin"))).unwrap();
        let (surfaces, hair) = capture.split_at(SURFACE_RECIPE_BYTES);
        assert_eq!(
            format!("{:x}", Sha256::digest(surfaces)),
            PINS[percent - 13]
        );
        let mut recipe = capture.clone();
        presets.encode_recipe(&key, &mut recipe).unwrap();
        recipe.truncate(SURFACE_RECIPE_BYTES);
        if percent == 13 {
            check_rejection(&mut presets, &recipe);
        }

        // Independently run the older transform with every correction zero.
        let mut zero = vec![0; hair.len()];
        let first = surfaces.len() - original_meshes.last().unwrap().len() * 12;
        guide_replay::transform(&presets.scratch, &surfaces[first..], &mut zero, false).unwrap();
        let (posed, guides) = presets
            .stage_composition(&key, Composition::Surface(recipe), &[])
            .unwrap();
        assert_eq!(posed.state_key(), Some(key.as_str()));
        let mut bytes = surfaces;
        for &id in PRESET_IDS {
            let points = &posed.meshes[id].vertices;
            same_positions(points, bytes.split_off(..points.len() * 12).unwrap());
        }
        assert!(bytes.is_empty());
        let mut projected = &zero[..];
        let mut original = hair.as_chunks::<12>().0.iter();
        for ((bank, returned), base) in posed.hair.iter().zip(&guides).zip(&rest) {
            assert_eq!(bank.anchors, base.anchors);
            assert_eq!(bank.weights, base.weights);
            assert_eq!(bank.radii, base.radii);
            assert_eq!(bank.positions, returned.positions);
            same_positions(
                &bank.positions,
                projected.split_off(..bank.positions.len() * 12).unwrap(),
            );
            for p in &bank.positions {
                let q = crate::triplet(*original.next().unwrap()).map(f32::from_bits);
                let distance2 = (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f32>();
                worst = worst.max(distance2.sqrt());
                squared += f64::from(distance2);
                count += 1;
            }
        }
        assert!(projected.is_empty() && original.len() == 0);
        presets.release();
        assert!(presets.scratch.state_key().is_none());
        for (&id, vertices) in PRESET_IDS.iter().zip(&original_meshes) {
            assert_eq!(&presets.scratch.meshes[id].vertices, vertices);
        }
        for (bank, base) in presets.scratch.hair.iter().zip(&rest) {
            assert_eq!(bank.positions, base.positions);
        }
    }
    assert_eq!(count, 20 * 1_433_542);
    // Tip displacements can exceed the separate one-micron root tolerance.
    assert!(worst < 2e-6 && (squared / count as f64).sqrt() < 1e-7);
    println!(
        "{count} projected points vs capture, RMS {:.6} microns, max {:.6} microns",
        (squared / count as f64).sqrt() * 1e6,
        worst * 1e6
    );
}
