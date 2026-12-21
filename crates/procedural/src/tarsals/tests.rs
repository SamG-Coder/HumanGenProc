use super::*;

#[test]
fn paired_closed_surfaces() {
    let bones = generate();
    assert_eq!(bones.len(), 14);
    let counts = [22648, 43988, 13158, 15318, 12614, 5194, 7070];
    for ((pair, (_, base)), n) in bones.chunks_exact(2).zip(BONES).zip(counts) {
        let left = &pair[0].1;
        let right = &pair[1].1;
        // Each side has its own seeded grain. The unmodified quad layout
        // is shared, with the loops reversed by the mirror operation.
        assert!(
            left.vertices
                .iter()
                .zip(&right.vertices)
                .any(|(a, b)| (a[0] + b[0]).abs() > 0.00001)
        );
        for (a, b) in left
            .triangles
            .chunks_exact(2)
            .zip(right.triangles.chunks_exact(2))
        {
            let [i, j, k] = a[0];
            let l = a[1][2];
            assert_eq!(a[1], [i, k, l]);
            assert_eq!(b, [[l, k, j], [l, j, i]]);
        }
        for ((name, mesh), (side, sign)) in pair.iter().zip([("left", 1.), ("right", -1.)]) {
            assert_eq!(name, &format!("{base} - {side}"));
            assert_eq!(mesh.vertices.len(), n);
            assert_eq!(mesh.triangles.len(), 2 * n - 4);
            for &[x, y, z] in &mesh.vertices {
                assert!((0.04..0.13).contains(&(x * sign)));
                assert!((0.0..0.08).contains(&y));
                assert!((-0.065..0.08).contains(&z));
            }
            let mut edges = Vec::with_capacity(3 * mesh.triangles.len());
            let mut volume = 0.;
            for &face in &mesh.triangles {
                let [x, y, z] =
                    face.map(|v| Vec3::from_array(mesh.vertices[v as usize]).as_dvec3());
                volume += x.dot(y.cross(z));
                let [a, b, c] = face;
                for (p, q) in [(a, b), (b, c), (c, a)] {
                    edges.push((p.min(q), p.max(q), p < q));
                }
            }
            assert!(volume > 0.);
            edges.sort_unstable();
            for pair in edges.chunk_by(|p, q| p.0 == q.0 && p.1 == q.1) {
                assert_eq!(pair.len(), 2);
                assert_ne!(pair[0].2, pair[1].2);
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires private .local/assembly"]
fn frozen_tarsals() {
    let assembly = crate::reference();
    let mut good = true;
    let bones = generate();
    assert_eq!(bones.len(), 14);
    for (name, mesh) in bones {
        let expected = assembly.meshes.iter().find(|m| m.name == name).unwrap();
        assert_eq!(expected.layer, "Foot");
        assert_eq!(mesh.vertices.len(), expected.vertices.len());
        assert_eq!(mesh.triangles.len(), expected.triangles.len());
        let bad = mesh
            .triangles
            .iter()
            .zip(&expected.triangles)
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            expected
                .polygon_indices
                .iter()
                .enumerate()
                .all(|(i, &v)| v as usize == i / 2)
        );
        let mut total = 0.;
        let mut worst = 0f64;
        for (&a, &b) in mesh.vertices.iter().zip(&expected.vertices) {
            let error = f64::from(Vec3::from_array(a).distance(Vec3::from_array(b))) * 1000.;
            total += error * error;
            worst = worst.max(error);
        }
        let rms = (total / mesh.vertices.len() as f64).sqrt();
        eprintln!(
            "{name}: {} vertices {bad} wrong triangles rms={rms:.8} mm max={worst:.8} mm",
            mesh.vertices.len()
        );
        good &= bad == 0 && worst < 0.0001 && rms < 0.00005;
    }
    assert!(good);
}
