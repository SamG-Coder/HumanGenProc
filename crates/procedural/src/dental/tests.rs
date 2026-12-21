use super::*;
use std::collections::HashMap;

#[test]
fn arches_and_root_guides() {
    let mut roots = 0;
    let mut count = [0; 8];
    for number in 1..=32 {
        let tooth = Tooth::layout(number);
        count[tooth.class - 1] += 1;
        roots += tooth.apices.len();
        assert!(tooth.center.x * tooth.side > 0.);
        assert_eq!(tooth.upper, number <= 16);
        assert!(tooth.tip.z > 7. && tooth.tip.z < 10.);
        assert!(tooth.apices.iter().all(|p| p.z < -10.));
        assert_eq!(tooth.contacts.len(), if tooth.class == 8 { 1 } else { 2 });
    }
    assert_eq!(roots, 52);
    assert_eq!(count, [4; 8]);
}

#[test]
fn closed_teeth_and_face_groups() {
    // Both arches, orientations and all three root counts.
    for (number, vertices, faces) in [
        (1, 13_202, 20_889),
        (12, 10_502, 16_994),
        (24, 7_602, 11_327),
        (25, 7_601, 11_351),
    ] {
        let (mesh, ids) = build(number, None);
        assert_eq!(mesh.vertices.len(), vertices);
        assert_eq!(mesh.triangles.len(), 2 * vertices - 4);
        assert_eq!(ids.len(), mesh.triangles.len());
        assert_eq!(ids.first(), Some(&0));
        assert_eq!(ids.last(), Some(&(faces - 1)));
        assert!(ids.windows(2).all(|w| w[1] == w[0] || w[1] == w[0] + 1));
        assert!(ids.windows(3).all(|w| w[2] != w[0]));
        let mut volume = 0.;
        let mut edges = HashMap::new();
        let origin = DVec3::from(mesh.vertices[0].map(f64::from));
        for &[a, b, c] in &mesh.triangles {
            let [p, q, r] = [a, b, c].map(|i| {
                let [x, y, z] = mesh.vertices[i as usize];
                assert!(x.abs() < 0.04 && (1.51..1.57).contains(&y) && (0.04..0.11).contains(&z));
                DVec3::from([x, y, z].map(f64::from)) - origin
            });
            assert!((q - p).cross(r - p).length_squared() > 0.);
            volume += p.dot(q.cross(r));
            for (x, y) in [(a, b), (b, c), (c, a)] {
                let uses = edges.entry([x.min(y), x.max(y)]).or_insert([0_u8; 2]);
                uses[usize::from(x > y)] += 1;
            }
        }
        assert!(volume > 0.);
        assert!(edges.values().all(|uses| *uses == [1, 1]));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private frame-240 assembly"]
fn frozen_dentition() {
    let assembly = crate::reference();
    let expected: Vec<_> = assembly
        .meshes
        .iter()
        .filter(|m| m.layer == "Dentition")
        .collect();
    let meshes = generate_with_polygons_and_axes(human_assembly::EXPORT_AXES).unwrap();
    assert_eq!(expected.len(), 32);
    assert_eq!(meshes.len(), 32);
    let mut peak = 0_f64;
    let mut squared = 0.;
    let mut count = 0;
    let mut triangles = 0;
    for ((name, mesh, ids), target) in meshes.iter().zip(expected) {
        assert_eq!(*name, target.name);
        assert_eq!(mesh.vertices.len(), target.vertices.len(), "{name}");
        assert_eq!(mesh.triangles.len(), target.triangles.len(), "{name}");
        assert!(
            mesh.triangles == target.triangles,
            "{name} triangle order or winding"
        );
        assert!(
            *ids == target.polygon_indices,
            "{name} source polygon order"
        );
        for (&p, &q) in mesh.vertices.iter().zip(&target.vertices) {
            let d = DVec3::from(p.map(f64::from)).distance(DVec3::from(q.map(f64::from)));
            assert!(
                d.is_finite() && d < 0.000_000_3,
                "{name} displacement {d} m"
            );
            peak = peak.max(d);
            squared += d * d;
            count += 1;
        }
        triangles += mesh.triangles.len();
    }
    assert_eq!((count, triangles), (345_861, 691_594));
    eprintln!(
        "{count} vertices, {triangles} triangles, RMS {:.6} µm, max {:.6} µm",
        (squared / count as f64).sqrt() * 1e6,
        peak * 1e6
    );
}

#[test]
fn jaw_chain_is_required() {
    let missing_parent = "Mandible,mesh,Cranium,1,2,3,4,5,6";
    let bad_coordinate = "Mandible,mesh,,1,2,3,NaN,5,6";
    for axes in ["", missing_parent, bad_coordinate] {
        assert!(generate_with_polygons_and_axes(axes).is_err());
    }
    assert!(neutral::Jaws::from_axes(human_assembly::EXPORT_AXES).is_ok());
}
