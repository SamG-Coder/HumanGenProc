use super::*;

#[test]
fn full_shells_have_the_original_topology() {
    let surfaces = generate();
    assert_eq!(surfaces.len(), 2);
    for ((name, mesh), (expected, vertices, faces)) in surfaces.iter().zip([
        ("Patella - left", 71438, 142872),
        ("Patella - right", 44067, 88130),
    ]) {
        assert_eq!(name, expected);
        assert_eq!(mesh.vertices.len(), vertices);
        assert_eq!(mesh.triangles.len(), faces);
        assert!(mesh.vertices.iter().flatten().all(|a| a.is_finite()));
        let mut edges = std::collections::HashMap::new();
        let mut volume = 0.;
        for &[a, b, c] in &mesh.triangles {
            let [x, y, z] =
                [a, b, c].map(|i| glam::DVec3::from(glam::Vec3::from(mesh.vertices[i as usize])));
            let n = (y - x).cross(z - x);
            assert!(n.length_squared() > 0.);
            volume += x.dot(n) / 6.;
            for (i, j) in [(a, b), (b, c), (c, a)] {
                let count = edges.entry((i.min(j), i.max(j))).or_insert([0_u32; 2]);
                count[usize::from(i > j)] += 1;
            }
        }
        assert!(edges.values().all(|&counts| counts == [1, 1]));
        assert_eq!(mesh.vertices.len() + mesh.triangles.len(), edges.len() + 2);
        assert!(volume > 0.);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires private original rest assembly"]
fn compare_native_patellae() {
    let body = crate::reference();
    for (name, mesh) in generate() {
        let r = body.meshes.iter().find(|m| m.name == name).unwrap();
        assert_eq!(mesh.vertices.len(), r.vertices.len());
        assert_eq!(mesh.triangles.len(), r.triangles.len());
        let different = mesh
            .triangles
            .iter()
            .zip(&r.triangles)
            .filter(|(a, b)| a != b)
            .count();
        let mut errors: Vec<_> = mesh
            .vertices
            .iter()
            .zip(&r.vertices)
            .map(|(&a, &b)| f64::from(glam::Vec3::from(a).distance(b.into())) * 1000.)
            .collect();
        errors.sort_by(f64::total_cmp);
        let n = errors.len();
        let rms = (errors.iter().map(|v| v * v).sum::<f64>() / n as f64).sqrt();
        let max = errors[n - 1];
        println!(
            "{name} {n} vertices, {} triangles, {different} changed, RMS {rms:.7} mm, p95 {:.7} mm, max {max:.7} mm",
            mesh.triangles.len(),
            errors[n * 95 / 100]
        );
        assert_eq!(different, 0);
        assert!(rms < 0.015 && max < 0.065);
    }
}
