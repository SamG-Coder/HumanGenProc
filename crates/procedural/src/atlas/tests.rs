use super::*;

#[test]
fn closed_atlas_has_three_canals() {
    let [(name, mesh, ids)]: [_; 1] = generate_with_polygons().try_into().unwrap();
    assert_eq!(name, "C1");
    assert_eq!(mesh.vertices.len(), 35_884);
    assert_eq!(mesh.triangles.len(), 71_776);
    assert!(ids.into_iter().eq(0..mesh.triangles.len() as u32));

    let mut edges = Vec::with_capacity(3 * mesh.triangles.len());
    let mut volume6 = 0.;
    for &[a, b, c] in &mesh.triangles {
        let [x, y, z] = [a, b, c].map(|i| Vec3::from(mesh.vertices[i as usize]).as_dvec3());
        assert!((y - x).cross(z - x).length_squared() > 0.);
        volume6 += x.dot(y.cross(z));
        for (i, j) in [(a, b), (b, c), (c, a)] {
            edges.push((i.min(j), i.max(j), i < j));
        }
    }
    assert!((12_635.0..12_637.0).contains(&(volume6 * 1e9 / 6.)));
    edges.sort_unstable();
    let mut count = 0;
    for pair in edges.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1) {
        assert_eq!(pair.len(), 2);
        assert_ne!(pair[0].2, pair[1].2);
        count += 1;
    }
    // Euler characteristic -4 for the spinal and two transverse foramina.
    assert_eq!(mesh.vertices.len() + mesh.triangles.len() + 4, count);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires private .local/assembly"]
fn frozen_atlas() {
    let assembly = crate::reference();
    let [(name, mesh, ids)]: [_; 1] = generate_with_polygons().try_into().unwrap();
    let expected = assembly.meshes.iter().find(|m| m.name == name).unwrap();
    assert_eq!(expected.layer, "Spine");
    assert_eq!(mesh.vertices.len(), expected.vertices.len());
    assert_eq!(mesh.triangles, expected.triangles);
    assert_eq!(ids, expected.polygon_indices);
    let mut squared = 0.;
    let mut peak = 0_f64;
    for (&p, &q) in mesh.vertices.iter().zip(&expected.vertices) {
        let mm = Vec3::from(p).as_dvec3().distance(Vec3::from(q).as_dvec3()) * 1000.;
        assert!(mm.is_finite());
        squared += mm * mm;
        peak = peak.max(mm);
    }
    let rms = (squared / mesh.vertices.len() as f64).sqrt();
    eprintln!(
        "{name} {} vertices, {} triangles, RMS {rms:.8} mm, max {peak:.8} mm",
        mesh.vertices.len(),
        mesh.triangles.len()
    );
    assert!(peak < 0.001);
}
