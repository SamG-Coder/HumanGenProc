use super::*;
use glam::Vec3;

#[test]
fn closed_outward_tibiae_with_source_polygons() {
    let pair = generate();
    assert_eq!(pair.len(), 2);
    for ((name, mesh), (expected, count, segments, sign)) in pair.into_iter().zip([
        ("Tibia - left", 47_234, 144, 1.),
        ("Tibia - right", 46_650, 136, -1.),
    ]) {
        assert_eq!(name, expected);
        assert_eq!(mesh.vertices.len(), count);
        assert_eq!(mesh.triangles.len(), 2 * count - 4);
        assert!(mesh.vertices.iter().all(|&[x, y, z]| {
            (0.04..0.12).contains(&(sign * x)) && (0.06..0.46).contains(&y) && z.abs() < 0.05
        }));

        let mut edges = Vec::with_capacity(mesh.triangles.len() * 3);
        let mut volume = 0.;
        for &triangle in &mesh.triangles {
            let [a, b, c] =
                triangle.map(|i| Vec3::from_array(mesh.vertices[i as usize]).as_dvec3());
            assert!((b - a).cross(c - a).length_squared() > 0.);
            volume += a.dot(b.cross(c)) / 6.;
            let [i, j, k] = triangle;
            edges.extend([(i, j), (j, k), (k, i)].map(|(u, v)| (u.min(v), u.max(v), u > v)));
        }
        assert!(volume > 0., "{name} signed volume {volume}");
        edges.sort_unstable();
        for pair in edges.chunks_exact(2) {
            let (a, b, reverse) = pair[0];
            assert!(!reverse);
            assert_eq!(pair[1], (a, b, true), "{name}");
        }

        let ids = polygon_ids(&name, &mesh);
        assert_eq!(ids.len(), mesh.triangles.len());
        let quads = count - 2 - segments;
        for (i, &id) in ids.iter().enumerate() {
            assert_eq!(id as usize, if i < 2 * quads { i / 2 } else { i - quads });
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private frame-240 assembly"]
fn compare_native_tibiae() {
    let body = crate::reference();
    let started = std::time::Instant::now();
    let pair = generate();
    eprintln!("Generated tibiae in {:?}", started.elapsed());
    for (name, mesh) in pair {
        let target = body.meshes.iter().find(|m| m.name == name).unwrap();
        assert_eq!(mesh.vertices.len(), target.vertices.len(), "{name}");
        assert_eq!(mesh.triangles.len(), target.triangles.len(), "{name}");
        for (i, (tri, original)) in mesh.triangles.iter().zip(&target.triangles).enumerate() {
            assert_eq!(tri, original, "{name} triangle {i}");
        }
        assert!(
            polygon_ids(&name, &mesh) == target.polygon_indices,
            "{name} polygon IDs"
        );

        let mut squared = 0.;
        let mut worst = (0., 0);
        for (i, (&a, &b)) in mesh.vertices.iter().zip(&target.vertices).enumerate() {
            let mm = Vec3::from_array(a)
                .as_dvec3()
                .distance(Vec3::from_array(b).as_dvec3())
                * 1000.;
            assert!(mm.is_finite(), "{name} vertex {i}");
            if mm > worst.0 {
                worst = (mm, i);
            }
            squared += mm * mm;
        }
        let n = mesh.vertices.len();
        let rms = (squared / n as f64).sqrt();
        eprintln!(
            "{name} {n} vertices, {} triangles, RMS {rms:.8} mm, maximum {:.8} mm at {}",
            mesh.triangles.len(),
            worst.0,
            worst.1
        );
        assert!(worst.0 < 0.001, "{name} displaced vertex {}", worst.1);
    }
}
