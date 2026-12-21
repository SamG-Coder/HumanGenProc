use super::*;
use std::collections::HashMap;

// FNV over all ordered corner and polygon indices keeps the test independent
// of any private model files.
fn order(ids: &[u32]) -> u64 {
    ids.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &index| {
        (hash ^ u64::from(index)).wrapping_mul(0x100_0000_01b3)
    })
}

#[test]
fn fused_hyoid() {
    let result = generate_with_polygons();
    assert_eq!(result.len(), 1);
    let (name, mesh, ids) = &result[0];
    assert_eq!(name, "Hyoid");
    assert_eq!(mesh.vertices.len(), 22_005);
    assert_eq!(mesh.triangles.len(), 44_006);
    assert_eq!(ids.len(), mesh.triangles.len());
    assert_eq!(order(mesh.triangles.as_flattened()), 0xb2ce_7f67_6ed1_4db2);
    assert_eq!(order(ids), 0x8b1f_a2d5_053e_d097);
    assert_eq!(ids.last(), Some(&38_427));
    assert_eq!(ids.first(), Some(&0));
    assert!(
        ids.windows(2)
            .all(|pair| pair[1] == pair[0] || pair[1] == pair[0] + 1)
    );
    assert!(!ids.windows(3).any(|p| p[0] == p[2]));
    let mut edges = HashMap::new();
    let mut parent: Vec<_> = (0..mesh.vertices.len()).collect();
    let mut volume6 = 0.;
    let origin = Vec3::from(mesh.vertices[0]).as_dvec3();
    let mut min = Vec3::MAX;
    let mut max = Vec3::MIN;
    for &xyz in &mesh.vertices {
        let p = Vec3::from(xyz);
        assert!(p.is_finite());
        min = min.min(p);
        max = max.max(p);
    }
    let extent = (max - min) * 1000.;
    assert!(
        (extent - Vec3::new(44.48, 13.73, 35.76))
            .abs()
            .max_element()
            < 0.02
    );
    assert!((1.490..1.492).contains(&min.y) && (0.021..0.024).contains(&min.z));
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for &[a, b, c] in &mesh.triangles {
        let [p, q, r] =
            [a, b, c].map(|i| Vec3::from(mesh.vertices[i as usize]).as_dvec3() - origin);
        assert!((q - p).cross(r - p).length_squared() > 0.);
        volume6 += p.dot(q.cross(r));
        for (x, y) in [(a, b), (b, c), (c, a)] {
            let counts = edges.entry([x.min(y), x.max(y)]).or_insert([0u8; 2]);
            counts[usize::from(x > y)] += 1;
            let u = root(&mut parent, x as usize);
            let v = root(&mut parent, y as usize);
            parent[u] = v;
        }
    }
    assert!(edges.values().all(|counts| *counts == [1, 1]));
    assert_eq!(mesh.vertices.len() + mesh.triangles.len(), edges.len() + 2);
    assert_eq!(
        parent.iter().enumerate().filter(|&(i, &p)| p == i).count(),
        1
    );
    let volume_mm3 = volume6 * 1e9 / 6.;
    assert!((volume_mm3 - 1980.5).abs() < 0.1, "volume {volume_mm3}");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private frame-240 assembly"]
fn frozen_hyoid() {
    let reference = crate::reference();
    let expected = reference.meshes.iter().find(|m| m.name == "Hyoid").unwrap();
    let (name, mesh, ids) = generate_with_polygons().pop().unwrap();
    assert_eq!(expected.name, name);
    assert_eq!(expected.layer, "Hyoid bone");
    assert_eq!(mesh.vertices.len(), expected.vertices.len());
    assert_eq!(mesh.triangles.len(), expected.triangles.len());
    assert!(
        mesh.triangles == expected.triangles,
        "ordered triangles differ"
    );
    assert!(ids == expected.polygon_indices, "polygon grouping differs");
    let changed = mesh
        .vertices
        .iter()
        .zip(&expected.vertices)
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(changed, 0, "frame-240 vertex coordinates changed");
}
