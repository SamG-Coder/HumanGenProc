use super::*;
use glam::Vec3;
use std::collections::HashMap;

#[test]
fn deterministic_geometry_and_face_groups() {
    let first = generate();
    let second = generate();
    assert_eq!(first.len(), second.len());
    for ((name, mesh), (other_name, other)) in first.iter().zip(&second) {
        assert_eq!(name, other_name);
        assert!(mesh.vertices == other.vertices, "{name} vertices changed");
        assert!(
            mesh.triangles == other.triangles,
            "{name} triangles changed"
        );
        let ids = polygon_ids(name, mesh);
        let quads = mesh.vertices.len() - 2 - SEGMENTS;
        assert_eq!(ids.len(), mesh.triangles.len());
        for (id, pair) in ids[..2 * quads].chunks_exact(2).enumerate() {
            assert_eq!(pair, [id as u32; 2]);
        }
        for (j, &id) in ids[2 * quads..].iter().enumerate() {
            assert_eq!(id as usize, quads + j);
        }
    }
}

#[test]
fn closed_outward_pairs() {
    let series = generate();
    assert_eq!(series.len(), 24);
    assert_eq!(
        series
            .iter()
            .map(|(_, mesh)| mesh.vertices.len())
            .sum::<usize>(),
        249_240
    );
    for (j, pair) in series.chunks_exact(2).enumerate() {
        let number = j + 1;
        assert_eq!(pair[0].0, format!("Rib {number} - left"));
        assert_eq!(pair[1].0, format!("Rib {number} - right"));
        assert_eq!(pair[0].1.vertices.len(), pair[1].1.vertices.len());
        for (a, b) in pair[0].1.vertices.iter().zip(&pair[1].1.vertices) {
            assert_eq!([-a[0], a[1], a[2]], *b);
            assert!(a[0] > 0. && a[0] < 0.16 && (1.10..1.46).contains(&a[1]) && a[2].abs() < 0.12);
        }
        for (name, mesh) in pair {
            assert_eq!(mesh.triangles.len(), 2 * (mesh.vertices.len() - 2));
            let mut edges = HashMap::with_capacity(mesh.triangles.len() * 3 / 2);
            let mut volume6 = 0.;
            let origin = Vec3::from_array(mesh.vertices[0]).as_dvec3();
            for &[a, b, c] in &mesh.triangles {
                let [p, q, r] = [a, b, c].map(|index| {
                    Vec3::from_array(mesh.vertices[index as usize]).as_dvec3() - origin
                });
                assert!((q - p).cross(r - p).length_squared() > 0.);
                volume6 += p.dot(q.cross(r));
                for [x, y] in [[a, b], [b, c], [c, a]] {
                    let counts = edges.entry([x.min(y), x.max(y)]).or_insert([0u8; 2]);
                    counts[usize::from(x > y)] += 1;
                }
            }
            assert!(volume6 > 0., "{name}: non-positive volume");
            assert!(
                edges.values().all(|counts| *counts == [1, 1]),
                "{name}: non-manifold edge"
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private frame-240 assembly"]
fn frozen_series() {
    let assembly = crate::reference();
    let ribs: Vec<_> = assembly
        .meshes
        .iter()
        .filter(|m| m.name.starts_with("Rib "))
        .collect();
    let series = generate();
    assert_eq!(ribs.len(), series.len());
    let mut worst = 0f64;
    let mut squared = 0.;
    let mut total = 0;
    for (name, mesh) in series {
        let expected = ribs.iter().find(|m| m.name == name).unwrap();
        assert_eq!(mesh.vertices.len(), expected.vertices.len(), "{name}");
        assert_eq!(mesh.triangles.len(), expected.triangles.len(), "{name}");
        let differences = mesh
            .triangles
            .iter()
            .zip(&expected.triangles)
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(differences, 0, "{name} triangle differences");
        assert!(
            polygon_ids(&name, &mesh) == expected.polygon_indices,
            "{name} polygon IDs"
        );
        let mut peak = 0f64;
        for (&p, &q) in mesh.vertices.iter().zip(&expected.vertices) {
            let distance = Vec3::from_array(p)
                .as_dvec3()
                .distance(Vec3::from_array(q).as_dvec3());
            assert!(distance.is_finite());
            squared += distance * distance;
            peak = peak.max(distance);
            total += 1;
        }
        eprintln!("{name} maximum displacement {:.4} µm", peak * 1e6);
        worst = worst.max(peak);
    }
    eprintln!(
        "{total} vertices, RMS {:.4} µm, maximum {:.4} µm",
        (squared / total as f64).sqrt() * 1e6,
        worst * 1e6
    );
    assert!(worst < 1e-6);
}
