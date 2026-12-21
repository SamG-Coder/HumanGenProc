use super::{fit::Contour, *};
use std::collections::BTreeSet;

#[cfg(not(target_arch = "wasm32"))]
#[path = "binding.rs"]
mod binding;

fn oval(x: f32, z: f32, width: f32, depth: f32) -> Contour {
    let points: [Vec3; 120] = std::array::from_fn(|i| {
        let (s, c) = (TAU * i as f32 / 120.).sin_cos();
        Vec3::new(x + width * s, 0., z + depth * c)
    });
    Contour::new(&points, -1., 1.).unwrap()
}

#[test]
fn rejects_missing_or_collapsed_fitting_strip() {
    assert!(Contour::new(&[], 0., 1.).is_err());
    assert!(Contour::new(&[Vec3::X; 120], -1., 1.).is_err());
}

#[test]
fn every_edge_has_a_reverse_with_the_same_motion_weights() {
    for dz in [0., 0.067] {
        let mut batch = Batch::default();
        let fit = Fit {
            band: oval(0., -0.01, 0.165, 0.146),
            waist: oval(0., -0.014, 0.168, 0.15),
            legs: [-1., 1.].map(|s| {
                [
                    oval(s * 0.089, s * dz, 0.072, 0.075),
                    oval(s * 0.090, s * dz * 0.94, 0.074, 0.078),
                ]
            }),
            tilted: dz != 0.,
            lo: Vec3::new(-0.19, 0.61, -0.17),
            hi: Vec3::new(0.19, 0.95, 0.14),
        };
        sew(&mut batch, &fit);
        assert_eq!(batch.vertices.len(), 12_484);
        assert_eq!(batch.indices.len(), 24_960 * 3);
        let mut directed = BTreeSet::new();
        let key = |i: u32| {
            let [x, y, z, n, color, _] = batch.vertices[i as usize];
            assert_eq!(color.to_ne_bytes()[3], 10);
            // Coincident centres of the folded hems have distinct UVs.
            // Any separation during animation would open a hole.
            (x, y, z, n.to_ne_bytes()[3])
        };
        for face in batch.indices.chunks_exact(3) {
            let [a, b, c] = [key(face[0]), key(face[1]), key(face[2])];
            for edge in [(a, b), (b, c), (c, a)] {
                assert_ne!(edge.0, edge.1);
                assert!(directed.insert(edge));
            }
        }
        assert!(directed.iter().all(|&(a, b)| directed.contains(&(b, a))));
    }
}
