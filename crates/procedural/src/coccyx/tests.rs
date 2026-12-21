use super::*;
use glam::Vec3;

#[test]
fn closed_fused_segments_in_standing_pose() {
    let mut parts = generate_with_polygons();
    assert_eq!(parts.len(), 1);
    let (name, mesh, ids) = parts.pop().unwrap();
    assert_eq!(name, "Coccyx");
    assert_eq!(mesh.vertices.len(), 14_451);
    assert_eq!(mesh.triangles.len(), 28_898);
    assert!(ids.iter().copied().eq(0..mesh.triangles.len() as u32));
    let hash = mesh
        .triangles
        .as_flattened()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325u64, |hash, &index| {
            (hash ^ u64::from(index)).wrapping_mul(0x100_0000_01b3)
        });
    assert_eq!(hash, 0x4bde_3a3f_8396_dd57);

    let mut lo = Vec3::MAX;
    let mut hi = Vec3::MIN;
    for &p in &mesh.vertices {
        let p = Vec3::from(p) * 1000.;
        assert!(p.is_finite());
        lo = lo.min(p);
        hi = hi.max(p);
    }
    assert!(
        (lo - Vec3::new(-16.664, 868.090, -92.509))
            .abs()
            .max_element()
            < 0.001
    );
    assert!(
        (hi - Vec3::new(17.575, 899.611, -66.318))
            .abs()
            .max_element()
            < 0.001
    );

    let mut edges = Vec::with_capacity(3 * mesh.triangles.len());
    let mut volume6 = 0.;
    let origin = Vec3::from(mesh.vertices[0]).as_dvec3();
    for &[a, b, c] in &mesh.triangles {
        let [p, q, r] =
            [a, b, c].map(|v| Vec3::from(mesh.vertices[v as usize]).as_dvec3() - origin);
        assert!((q - p).cross(r - p).length_squared() > 0.);
        volume6 += p.dot(q.cross(r));
        for (x, y) in [(a, b), (b, c), (c, a)] {
            edges.push((x.min(y), x.max(y), x < y));
        }
    }
    edges.sort_unstable();
    for ring in edges.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1) {
        assert_eq!(ring.len(), 2);
        assert_ne!(ring[0].2, ring[1].2);
    }
    let volume = volume6 * 1e9 / 6.;
    assert!(
        (volume - 3584.226).abs() < 0.02,
        "signed volume {volume} mm^3"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private frame-240 assembly"]
fn frozen_coccyx() {
    let reference = crate::reference();
    let (name, mesh, ids) = generate_with_polygons().pop().unwrap();
    let expected = reference.meshes.iter().find(|m| m.name == name).unwrap();
    assert_eq!(expected.layer, "Spine");
    assert_eq!(mesh.vertices.len(), expected.vertices.len());
    assert!(
        ids == expected.polygon_indices,
        "ordered polygon IDs changed"
    );
    assert!(
        mesh.triangles == expected.triangles,
        "ordered triangles changed"
    );
    // The neutral rig introduces a final single-precision rounding step
    // after the authored standing pose. Compare coordinates by vertex ID.
    let mut peak = 0.0_f64;
    let mut total = 0.;
    for (&actual, &want) in mesh.vertices.iter().zip(&expected.vertices) {
        let mm = Vec3::from(actual)
            .as_dvec3()
            .distance(Vec3::from(want).as_dvec3())
            * 1000.;
        assert!(mm.is_finite());
        peak = peak.max(mm);
        total += mm * mm;
    }
    let rms = (total / mesh.vertices.len() as f64).sqrt();
    eprintln!("Coccyx max {peak:.9} mm, RMS {rms:.9} mm");
    assert!(peak < 0.00013 && rms < 0.00008);
}
