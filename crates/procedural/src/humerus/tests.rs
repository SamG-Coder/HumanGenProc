use super::*;
use glam::Vec3;

// Ordered words from the frame-240 source triangles and polygon indices.
fn checksum(words: impl Iterator<Item = u32>) -> u32 {
    words.fold(2_166_136_261, |h, x| (h ^ x).wrapping_mul(16_777_619))
}

#[test]
fn closed_ordered_humeri() {
    let pair = generate_with_polygons();
    assert_eq!(pair.len(), 2);
    for ((name, mesh, ids), (expected, sign, polygons, faces_hash, ids_hash)) in
        pair.into_iter().zip([
            (LEFT, 1., 99_293, 0x21f8_0545, 0x793e_b784),
            (RIGHT, -1., 98_998, 0x9093_dca7, 0xe658_6213),
        ])
    {
        assert_eq!(name, expected);
        assert_eq!(mesh.vertices.len(), 59_002);
        assert_eq!(mesh.triangles.len(), 118_000);
        assert_eq!(ids.len(), mesh.triangles.len());
        assert_eq!(ids.last(), Some(&(polygons - 1)));
        assert_eq!(
            checksum(mesh.triangles.iter().flatten().copied()),
            faces_hash,
            "{name} triangle order"
        );
        assert_eq!(
            checksum(ids.into_iter()),
            ids_hash,
            "{name} polygon grouping"
        );
        assert!(
            mesh.vertices
                .iter()
                .all(|&[x, y, z]| (0.15..0.241).contains(&(x * sign))
                    && (1.09..1.44).contains(&y)
                    && z.abs() < 0.03)
        );
        let mut edges = Vec::with_capacity(3 * mesh.triangles.len());
        let mut volume = 0.;
        for face in mesh.triangles {
            let [a, b, c] = face.map(|i| Vec3::from(mesh.vertices[i as usize]).as_dvec3());
            assert!((b - a).cross(c - a).length_squared() > 0.);
            volume += a.dot(b.cross(c)) / 6.;
            let [i, j, k] = face;
            for (u, v) in [(i, j), (j, k), (k, i)] {
                edges.push((u.min(v), u.max(v), u < v));
            }
        }
        assert!(volume > 0., "{name} signed volume {volume}");
        edges.sort_unstable();
        for pair in edges.chunks_exact(2) {
            let (a, b, forward) = pair[0];
            assert!(!forward);
            assert_eq!(pair[1], (a, b, true), "{name}");
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private frame-240 assembly"]
fn compare_native_humeri() {
    let reference = crate::reference();
    let start = std::time::Instant::now();
    let pair = generate_with_polygons();
    println!("Humerus pair generated in {:?}", start.elapsed());
    for (name, mesh, ids) in pair {
        let target = reference.meshes.iter().find(|m| m.name == name).unwrap();
        assert_eq!(mesh.vertices.len(), target.vertices.len(), "{name}");
        assert_eq!(mesh.triangles.len(), target.triangles.len(), "{name}");
        assert_eq!(ids.len(), target.polygon_indices.len(), "{name}");
        for (i, (&tri, &original)) in mesh.triangles.iter().zip(&target.triangles).enumerate() {
            assert_eq!(tri, original, "{name} triangle {i}");
            assert_eq!(
                ids[i], target.polygon_indices[i],
                "{name} polygon at triangle {i}"
            );
        }
        let mut worst = 0_f64;
        let mut sum = 0.;
        for (&a, &b) in mesh.vertices.iter().zip(&target.vertices) {
            let mm = Vec3::from(a).as_dvec3().distance(Vec3::from(b).as_dvec3()) * 1000.;
            assert!(mm.is_finite());
            sum += mm * mm;
            worst = worst.max(mm);
        }
        let rms = (sum / mesh.vertices.len() as f64).sqrt();
        println!(
            "{name} {} vertices and {} triangles, RMS {rms:.8} mm, worst {worst:.8} mm",
            mesh.vertices.len(),
            mesh.triangles.len()
        );
        assert!(worst < 0.001, "{name}");
    }
}
