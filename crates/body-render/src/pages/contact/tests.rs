use super::*;
use glam::Vec2;
use human_assembly::states::Presets;
use std::{fs, path::Path};

// Orthographic camera looking along -Z. Intersect entire surfaces, including
// the inner shell. The expected intersection need not be a moved triangle.
fn nearest(vertices: &[Point], faces: &[[u32; 3]], sample: Vec2) -> f32 {
    let mut depth = f32::NEG_INFINITY;
    for face in faces {
        let [a, b, c] = face.map(|i| Vec3::from(vertices[i as usize]));
        if sample.x < a.x.min(b.x).min(c.x) || sample.x > a.x.max(b.x).max(c.x) {
            continue;
        }
        let ab = (b - a).truncate();
        let ac = (c - a).truncate();
        let d = ab.perp_dot(ac);
        if d == 0. {
            continue;
        }
        let p = sample - a.truncate();
        let u = p.perp_dot(ac) / d;
        let v = ab.perp_dot(p) / d;
        if u >= 0. && v >= 0. && u + v <= 1. {
            depth = depth.max(a.z + (b.z - a.z) * u + (c.z - a.z) * v);
        }
    }
    assert!(depth.is_finite(), "missing surface at {sample}");
    depth
}

#[test]
fn chooses_visible_intersection_with_either_winding() {
    let points = [
        [0., 0., 0.],
        [1., 0., 0.],
        [0., 1., 0.],
        [0., 0., 1.],
        [1., 0., 2.],
        [0., 1., 1.],
    ];
    let ray = Vec2::splat(0.25);
    for face in [[3, 4, 5], [4, 3, 5]] {
        assert_eq!(nearest(&points, &[[0, 1, 2], face, [1, 1, 1]], ray), 1.25);
    }
}

#[test]
#[ignore = "requires the original assembly and 20 private body compositions"]
fn two_inverted_offsets_restore_occlusion_in_all_compositions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let base = human_assembly::load_reader(
        &fs::read_to_string(root.join("assembly/manifest.json")).unwrap(),
        fs::File::open(root.join("assembly/data.bin")).unwrap(),
    )
    .unwrap();
    let mut presets = Presets::capture(&base).unwrap();
    drop(base);
    let state = fs::read(root.join("fat/14.bin")).unwrap();
    let (reference, _) = presets.stage("fat/14", &state, &[]).unwrap();
    let contacts = bind(reference).unwrap();
    assert_eq!(contacts.len(), 2);
    // Two observed pixels in the 1100 x 1200 head export at seed 838865.
    // Follow the same local positions through subsequent composition edits.
    let scale = 600. * 6. * 0.99 * 1758. / 1733.3918;
    let rays = [
        Vec2::new(324.5 - 550., 600. - 364.5),
        Vec2::new(736.5 - 550., 600. - 817.5),
    ];
    let local: [Vec2; 2] = std::array::from_fn(|k| {
        let p = reference.meshes[1652].vertices[contacts[k].skin];
        rays[k] / scale + Vec2::Y * 1.598 - Vec3::from(p).truncate()
    });
    let mut min_before = f32::INFINITY;
    let mut max_after = f32::NEG_INFINITY;
    for percent in 12..=32 {
        let (key, bytes) = if percent == 12 {
            (String::new(), Vec::new())
        } else {
            let key = format!("fat/{percent}");
            let bytes = fs::read(root.join(format!("{key}.bin"))).unwrap();
            (key, bytes)
        };
        let (body, _) = presets.stage(&key, &bytes, &[]).unwrap();
        let rebound = bind(body).unwrap_or_else(|e| panic!("{percent}% {e}"));
        assert_eq!(rebound.len(), contacts.len());
        let fat = &body.meshes[57];
        let skin = &body.meshes[1652];
        let fitted = project(&contacts, fat, &skin.vertices).unwrap();
        assert_eq!(
            fitted
                .iter()
                .zip(&fat.vertices)
                .filter(|(a, b)| a != b)
                .count(),
            4
        );
        for (k, c) in contacts.iter().enumerate() {
            assert_eq!(c.outer, rebound[k].outer);
            assert_eq!(c.skin, rebound[k].skin);
            assert_eq!(c.neighbours, rebound[k].neighbours);
            let x = Vec3::from(skin.vertices[c.skin]);
            let lengths = |vertices: &[Point]| {
                let a = Vec3::from(vertices[c.outer]);
                let b = Vec3::from(vertices[c.outer + COUNT]);
                [x.distance(a), a.distance(b)]
            };
            for (a, b) in lengths(&fitted).into_iter().zip(lengths(&fat.vertices)) {
                assert!((a - b).abs() < 0.000_000_3);
            }
            let sample = x.truncate() + local[k];
            let z = nearest(&skin.vertices, &skin.triangles, sample);
            let before = nearest(&fat.vertices, &fat.triangles, sample) - z;
            let after = nearest(&fitted, &fat.triangles, sample) - z;
            min_before = min_before.min(before);
            max_after = max_after.max(after);
            assert!(
                before > 0. && after < 0.,
                "{percent}% site {k} before {before} after {after}"
            );
        }
    }
    eprintln!(
        "42 rays in mm: min protrusion {:.4}, min restored gap {:.4}",
        min_before * 1000.,
        -max_after * 1000.
    );
}
