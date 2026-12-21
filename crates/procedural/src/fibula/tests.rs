use super::*;

#[test]
fn paired_lofts_are_closed_and_oriented() {
    use std::collections::HashSet;

    let pair = generate();
    assert_eq!(pair.len(), 2);
    for ((name, surface), (expected, count, sign)) in pair.into_iter().zip([
        ("Fibula - left", 49_170, 1.0),
        ("Fibula - right", 37_050, -1.0),
    ]) {
        assert_eq!(name, expected);
        assert!(
            surface
                .vertices
                .iter()
                .all(|p| p[0] * sign > 0.0 && p[1] > 0.0)
        );
        assert_eq!(surface.vertices.len(), count, "{name}");
        assert_eq!(surface.triangles.len(), 2 * count - 4, "{name}");
        let ids = polygon_ids(&name, &surface);
        assert_eq!(ids.len(), surface.triangles.len(), "{name}");
        let polygons = if sign > 0.0 { 49_168 } else { 37_136 };
        let quads = ids.len() - polygons;
        for (i, &id) in ids.iter().enumerate() {
            let expected = if i < 2 * quads { i / 2 } else { i - quads };
            assert_eq!(id as usize, expected, "{name} triangle {i}");
        }
        let mut edges = HashSet::with_capacity(3 * surface.triangles.len());
        let mut volume = 0.;
        for &[i, j, k] in &surface.triangles {
            let [a, b, c] =
                [i, j, k].map(|id| glam::Vec3::from(surface.vertices[id as usize]).as_dvec3());
            assert!((b - a).cross(c - a).length_squared() > 0., "{name}");
            volume += a.dot(b.cross(c));
            for edge in [(i, j), (j, k), (k, i)] {
                assert!(edges.insert(edge), "{name} duplicate edge {edge:?}");
            }
        }
        assert!(volume > 0., "{name}");
        assert!(
            edges.iter().all(|&(a, b)| edges.contains(&(b, a))),
            "{name}"
        );
    }
}

#[test]
fn seeded_relief_matches_original_perlin() {
    // Independent mathutils.noise_vector probes in noise space. These check
    // the seed, all three gradient components and the wrapping lattice.
    for (point, expected) in [
        ([0., 0., 0.], 0.02657735),
        ([1.125, -0.125, 2.5], -0.18589765),
        ([25.75, 3.5, 266.5], 0.03040063),
        ([80.25, 4.75, 420.125], -0.29563802),
    ] {
        let [x, y, z] = point;
        let actual = perlin::field(x, y, z);
        assert!(
            (actual - expected).abs() < 1.0e-6,
            "{point:?} yielded {actual}"
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private rest assembly"]
fn compare_native_fibulae() {
    let body = crate::reference();
    let started = std::time::Instant::now();
    let result = generate();
    println!("Fibula construction took {:?}", started.elapsed());
    for (name, surface) in result {
        let expected = body.meshes.iter().find(|m| m.name == name).unwrap();
        assert_eq!(surface.vertices.len(), expected.vertices.len(), "{name}");
        assert_eq!(surface.triangles.len(), expected.triangles.len(), "{name}");
        assert!(
            polygon_ids(&name, &surface) == expected.polygon_indices,
            "{name} polygon IDs"
        );
        let mismatches = surface
            .triangles
            .iter()
            .zip(&expected.triangles)
            .filter(|(a, b)| a != b)
            .count();
        let mut errors: Vec<_> = surface
            .vertices
            .iter()
            .zip(&expected.vertices)
            .map(|(&a, &b)| glam::Vec3::from(a).distance(b.into()) * 1000.0)
            .collect();
        let n = errors.len();
        let worst = errors
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .unwrap()
            .0;
        errors.sort_by(f32::total_cmp);
        let rms = (errors.iter().map(|&e| f64::from(e).powi(2)).sum::<f64>() / n as f64).sqrt();
        println!(
            "{name} {n} vertices, {mismatches} different triangles, RMS {rms:.8} mm, p95 {:.8} mm, max {:.8} mm at {worst}",
            errors[n * 95 / 100],
            errors[n - 1]
        );
        assert_eq!(mismatches, 0, "{name}");
        assert!(errors[n - 1] < 0.0001, "{name}");
    }
}
