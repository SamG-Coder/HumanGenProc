use super::*;
use std::collections::HashSet;

// FNV over the ordered indices gives a compact check of corner rotations,
// quad diagonals and face grouping without shipping any geometric fixture.
fn order(values: &[u32]) -> u64 {
    values.iter().fold(0xcbf2_9ce4_8422_2325, |h, &i| {
        (h ^ u64::from(i)).wrapping_mul(0x100_0000_01b3)
    })
}

#[test]
fn closed_source_lofts() {
    let base = loft::construct();
    assert_eq!(base.vertices.len(), 33_812);
    assert_eq!(base.triangles.len(), 67_604);
    assert_eq!(order(base.triangles.as_flattened()), 0x0949_beb1_705b_9445);
    // Each of the five lofts closes separately before the first remesh.
    assert_eq!(2 * base.vertices.len() - base.triangles.len(), 4 * 5);
    closed(&base);
}

fn closed(surface: &Surface) {
    let mut edges = HashSet::with_capacity(3 * surface.triangles.len());
    for &[a, b, c] in &surface.triangles {
        for e in [(a, b), (b, c), (c, a)] {
            assert!(edges.insert(e), "duplicate directed edge {e:?}");
        }
    }
    assert!(edges.iter().all(|&(a, b)| edges.contains(&(b, a))));
}

#[test]
fn paired_scapulae() {
    let pair = generate_with_polygons();
    assert_eq!(pair.len(), 2);
    for ((name, surface, ids), (side, sign, face_order, area, volume)) in pair.iter().zip([
        ("left", 1., 0x9f8d_f0b1_dab1_8124, 42_201.755, 107_233.050),
        ("right", -1., 0xb243_c70d_3147_53d3, 42_428.977, 107_369.342),
    ]) {
        assert_eq!(name, &format!("Scapula - {side}"));
        assert_eq!(surface.vertices.len(), 81_651);
        assert_eq!(surface.triangles.len(), 163_298);
        assert_eq!(order(surface.triangles.as_flattened()), face_order);
        assert_eq!(ids.len(), surface.triangles.len());
        assert_eq!(order(ids), 0x5fa0_2473_4edc_35bf);
        assert_eq!(ids.last(), Some(&137_849));
        assert_eq!(ids.windows(2).filter(|p| p[0] == p[1]).count(), 25_448);
        closed(surface);
        for &[x, y, z] in &surface.vertices {
            assert!((0.044..0.183).contains(&(x * sign)));
            assert!((1.277..1.452).contains(&y));
            assert!((-0.124..0.034).contains(&z));
        }
        let point = |i: u32| Vec3::from(surface.vertices[i as usize]).as_dvec3() * 1000.;
        let origin = point(0);
        let (mut mm2, mut mm3) = (0., 0.);
        for &tri in &surface.triangles {
            let [a, b, c] = tri.map(|i| point(i) - origin);
            let cross = (b - a).cross(c - a);
            assert!(cross.length_squared() > 0.);
            mm2 += cross.length() / 2.;
            mm3 += a.dot(b.cross(c)) / 6.;
        }
        assert!((mm2 - area).abs() < 0.1, "{name} {mm2} mm²");
        assert!((mm3 - volume).abs() < 0.1, "{name} {mm3} mm³");
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private frame-240 assembly"]
fn compare_frozen_scapulae() {
    let reference = crate::reference();
    let start = std::time::Instant::now();
    let generated = generate_with_polygons();
    eprintln!("Both scapulae built in {:?}", start.elapsed());
    for (name, mesh, ids) in generated {
        let expected = reference.meshes.iter().find(|m| m.name == name).unwrap();
        assert_eq!(mesh.vertices.len(), expected.vertices.len(), "{name}");
        assert_eq!(mesh.triangles.len(), expected.triangles.len(), "{name}");
        let differences = mesh
            .triangles
            .iter()
            .zip(&expected.triangles)
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(differences, 0, "{name} ordered triangle mismatches");
        assert!(ids == expected.polygon_indices, "{name} polygon IDs");
        let mut peak = 0f64;
        let mut squared = 0.;
        for (&a, &b) in mesh.vertices.iter().zip(&expected.vertices) {
            let mm = Vec3::from(a).as_dvec3().distance(Vec3::from(b).as_dvec3()) * 1000.;
            assert!(mm.is_finite());
            peak = peak.max(mm);
            squared += mm * mm;
        }
        let rms = (squared / mesh.vertices.len() as f64).sqrt();
        eprintln!("{name} RMS {rms:.8} mm max {peak:.8} mm");
        assert!(peak < 0.001, "{name} displacement");
    }
}
