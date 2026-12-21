use super::*;

#[test]
fn closed_axis_has_three_passages() {
    let generated = generate_with_polygons();
    assert_eq!(generated.len(), 1);
    let (name, mesh, ids) = &generated[0];
    assert_eq!(name, "C2");
    assert_eq!(mesh.vertices.len(), 19_194);
    assert_eq!(mesh.triangles.len(), 38_396);
    assert!(ids.iter().copied().eq(0..mesh.triangles.len() as u32));
    let mut edges = Vec::with_capacity(mesh.triangles.len() * 3);
    let mut volume6 = 0.;
    for &[a, b, c] in &mesh.triangles {
        let [u, v, w] = [a, b, c].map(|i| Vec3::from(mesh.vertices[i as usize]).as_dvec3() * 1000.);
        assert!((v - u).cross(w - u).length_squared() > 0.);
        volume6 += u.dot(v.cross(w));
        for (i, j) in [(a, b), (b, c), (c, a)] {
            edges.push((i.min(j), i.max(j), i < j));
        }
    }
    assert!((volume6 / 6. - 14_154.866).abs() < 0.02);
    edges.sort_unstable();
    for pair in edges.chunks_exact(2) {
        let (a, b, forward) = pair[0];
        assert_eq!(pair[1], (a, b, !forward));
    }
    // The vertebral canal and paired transverse foramina give Euler -4.
    assert_eq!(
        mesh.vertices.len() + mesh.triangles.len() + 4,
        edges.len() / 2
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires private .local/assembly"]
fn frozen_axis() {
    let assembly = crate::reference();
    let (name, mesh, ids) = generate_with_polygons().pop().unwrap();
    let expected = assembly.meshes.iter().find(|m| m.name == name).unwrap();
    assert_eq!(expected.layer, "Spine");
    assert_eq!(mesh.vertices.len(), expected.vertices.len());
    assert_eq!(mesh.triangles.len(), expected.triangles.len());
    assert_eq!(ids.len(), expected.polygon_indices.len());
    for (i, &tri) in mesh.triangles.iter().enumerate() {
        assert_eq!(tri, expected.triangles[i], "C2 triangle {i}");
        assert_eq!(ids[i], expected.polygon_indices[i], "C2 polygon {i}");
    }
    let mut peak = 0f64;
    let mut squared = 0.;
    for (&p, &q) in mesh.vertices.iter().zip(&expected.vertices) {
        let mm = Vec3::from(p).as_dvec3().distance(Vec3::from(q).as_dvec3()) * 1000.;
        assert!(mm.is_finite());
        squared += mm * mm;
        peak = peak.max(mm);
    }
    let rms = (squared / mesh.vertices.len() as f64).sqrt();
    eprintln!("C2 RMS {rms:.9} mm, max {peak:.9} mm");
    assert!(peak < 0.001);
}
