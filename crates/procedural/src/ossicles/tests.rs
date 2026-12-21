use super::*;
use glam::Vec3;
use std::collections::HashMap;

#[test]
fn single_inside_sample_has_six_ordered_quads() {
    let mut grid = [1.; 27];
    grid[13] = -1.;
    let (v, q) = volume::surface_nets([3; 3], &grid);
    assert_eq!(v.len(), 8);
    assert_eq!(
        q,
        [
            [1, 3, 2, 0],
            [4, 6, 7, 5],
            [4, 5, 1, 0],
            [2, 3, 7, 6],
            [2, 6, 4, 0],
            [1, 5, 7, 3],
        ]
    );
    for (i, point) in v.iter().enumerate() {
        let expected = [4, 2, 1].map(|mask| if i & mask == 0 { 5. / 6. } else { 7. / 6. });
        assert_eq!(point.to_array(), expected);
    }
}

#[test]
fn single_precision_crossing_precedes_double_precision_cell_average() {
    let mut grid = [2f32; 27];
    grid[13] = -1.;
    let (v, faces) = volume::surface_nets_f32([3; 3], &grid);
    let (other, other_faces) = volume::surface_nets([3; 3], &grid.map(f64::from));
    assert_eq!(faces, other_faces);
    assert_eq!(v[0].x, (2. + f64::from(2f32 / 3.)) / 3.);
    assert_eq!(v[7].x, (3. + f64::from(1f32 / 3.)) / 3.);
    assert_ne!(v[0].x, other[0].x);
}

#[test]
fn closed_mirrored_chain_with_stapes_opening() {
    let meshes = generate_with_polygons();
    assert_eq!(meshes.len(), 6);
    let expected = [("Incus", 25_172), ("Malleus", 22_703), ("Stapes", 23_193)];
    for (pair, (bone, polygons)) in meshes.chunks_exact(2).zip(expected) {
        let (left_name, left, ids) = &pair[0];
        let (right_name, right, right_ids) = &pair[1];
        assert_eq!(left_name, &format!("{bone} - left"));
        assert_eq!(right_name, &format!("{bone} - right"));
        assert!(ids == right_ids);
        assert_eq!(ids[0], 0);
        assert_eq!(ids.last(), Some(&(polygons - 1)));
        assert!(ids.windows(2).all(|w| w[1] == w[0] || w[1] == w[0] + 1));
        assert!(ids.windows(3).all(|w| w[2] != w[0]));
        for (&[x, y, z], p) in left.vertices.iter().zip(&right.vertices) {
            assert_eq!([-x, y, z], *p);
            assert!((0.045..0.052).contains(&x) && (1.584..1.594).contains(&y) && z.abs() < 0.005);
        }
        for (name, surface, ids) in pair {
            let chi = if bone == "Stapes" { 0 } else { 2 };
            assert_eq!(surface.vertices.len(), 17_500 + chi, "{name}");
            assert_eq!(surface.triangles.len(), 35_000, "{name}");
            assert_eq!(surface.triangles.len(), ids.len());
            let origin = Vec3::from(surface.vertices[0]).as_dvec3();
            let mut incidence = HashMap::new();
            let mut volume6 = 0.;
            for &[a, b, c] in &surface.triangles {
                let [p, q, r] = [a, b, c]
                    .map(|index| Vec3::from(surface.vertices[index as usize]).as_dvec3() - origin);
                assert!((q - p).cross(r - p).length_squared() > 0., "{name}");
                volume6 += p.dot(q.cross(r));
                for [x, y] in [[a, b], [b, c], [c, a]] {
                    let counts = incidence.entry([x.min(y), x.max(y)]).or_insert([0u8; 2]);
                    counts[usize::from(x > y)] += 1;
                }
            }
            assert!(volume6 > 0., "{name} face winding");
            assert!(
                incidence.values().all(|c| *c == [1, 1]),
                "{name} edge incidence"
            );
            assert_eq!(
                surface.vertices.len() + surface.triangles.len(),
                incidence.len() + chi
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private frame-240 assembly"]
fn frozen_middle_ear() {
    let assembly = crate::reference();
    let expected: Vec<_> = assembly
        .meshes
        .iter()
        .filter(|m| m.layer == "Middle ear")
        .collect();
    let generated = generate_with_polygons();
    assert_eq!(generated.len(), expected.len());
    let mut squared = 0.;
    let mut count = 0usize;
    let mut peak = 0f64;
    for ((name, surface, ids), reference) in generated.iter().zip(expected) {
        assert_eq!(name, &reference.name);
        assert_eq!(surface.vertices.len(), reference.vertices.len(), "{name}");
        assert_eq!(surface.triangles.len(), reference.triangles.len(), "{name}");
        let mismatches = surface
            .triangles
            .iter()
            .zip(&reference.triangles)
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(mismatches, 0, "{name} triangle order");
        assert!(ids == &reference.polygon_indices, "{name} polygon IDs");
        let mut worst = 0f64;
        for (&v, &r) in surface.vertices.iter().zip(&reference.vertices) {
            let distance = Vec3::from(v).as_dvec3().distance(Vec3::from(r).as_dvec3());
            assert!(distance.is_finite());
            squared += distance * distance;
            worst = worst.max(distance);
            count += 1;
        }
        eprintln!("{name} maximum displacement {:.4} µm", worst * 1e6);
        peak = peak.max(worst);
    }
    eprintln!(
        "{count} vertices, RMS {:.4} µm, maximum {:.4} µm",
        (squared / count as f64).sqrt() * 1e6,
        peak * 1e6
    );
    assert!(peak < 1e-6);
}
