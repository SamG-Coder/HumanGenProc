use super::*;

#[test]
fn surface_nets_preserve_cell_order_and_mirror_winding() {
    let grid = net::Grid {
        origin: [-3.; 3],
        step: 1.,
        size: [7; 3],
    };
    // A single interior sample yields eight active cells. For the right
    // side, filtering adds 1/2 on each axis of this quadratic field.
    let distance = |x: f32, y: f32, k: usize| f64::from(x * x + y * y) + (k as f64 - 3.).powi(2);
    let left = grid.build::<false>(|x, y, k| distance(x, y, k) - 0.25);
    let right = grid.build::<true>(|x, y, k| distance(x, y, k) - 1.75);
    assert_eq!(left.vertices.len(), 8);
    assert_eq!(right.vertices.len(), 8);
    assert_eq!(left.quads.len(), 6);
    assert_eq!(right.quads.len(), 6);
    assert_eq!(left.quads[0], [2, 0, 1, 3]);
    assert_eq!(left.quads[1], [7, 5, 4, 6]);
    for (mut a, b) in left.quads.into_iter().zip(right.quads) {
        a.reverse();
        assert_eq!(a, b);
    }
    for (i, (a, b)) in left.vertices.into_iter().zip(right.vertices).enumerate() {
        let side = |bit| if i & bit == 0 { -1. } else { 1. };
        assert_eq!(a[2], if i % 2 == 0 { 456. } else { 929. });
        assert_eq!(a[0], side(4) / 12.);
        assert_eq!(a[1], side(2) / 12.);
        let expected = Vec3::new(-side(4), side(2), side(1)) / 12.;
        assert!(Vec3::from(b).distance(expected) < 3e-7);
    }
}
#[test]
fn standing_surfaces_are_closed_and_outward() {
    use std::collections::HashSet;
    let pair = generate_with_polygons();
    assert_eq!(pair.len(), 2);
    for ((name, surface, ids), (expected, side, n, polygons)) in pair
        .into_iter()
        .zip([(LEFT, 1., 75_002, 116_844), (RIGHT, -1., 44_000, 87_996)])
    {
        assert_eq!(name, expected);
        assert_eq!(surface.vertices.len(), n, "{name}");
        assert_eq!(surface.triangles.len(), 2 * n - 4, "{name}");
        assert_eq!(ids.len(), surface.triangles.len());
        assert_eq!(ids.first(), Some(&0));
        assert_eq!(ids.last(), Some(&(polygons - 1)));
        assert!(ids.windows(2).all(|p| p[1] == p[0] || p[1] == p[0] + 1));
        assert!(
            surface
                .vertices
                .iter()
                .all(|p| p[0] * side > 0. && (0.45..0.94).contains(&p[1]))
        );
        let mut edges = HashSet::with_capacity(3 * surface.triangles.len());
        let mut volume = 0.;
        for &[i, j, k] in &surface.triangles {
            let [a, b, c] =
                [i, j, k].map(|id| Vec3::from(surface.vertices[id as usize]).as_dvec3());
            assert!((b - a).cross(c - a).length_squared() > 0.);
            volume += a.dot(b.cross(c));
            for edge in [(i, j), (j, k), (k, i)] {
                assert!(edges.insert(edge), "{name} repeated edge {edge:?}");
            }
        }
        assert!(volume > 0.);
        assert!(edges.iter().all(|&(a, b)| edges.contains(&(b, a))));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private rest assembly"]
fn compare_native_femora() {
    let body = crate::reference();
    let start = std::time::Instant::now();
    let meshes = generate_with_polygons();
    println!("Femur pair constructed in {:?}", start.elapsed());
    for (name, surface, ids) in meshes {
        let reference = body.meshes.iter().find(|m| m.name == name).unwrap();
        assert_eq!(surface.vertices.len(), reference.vertices.len(), "{name}");
        assert_eq!(surface.triangles.len(), reference.triangles.len(), "{name}");
        let faces = surface
            .triangles
            .iter()
            .zip(&reference.triangles)
            .filter(|(a, b)| a != b)
            .count();
        let polygons = ids
            .iter()
            .zip(&reference.polygon_indices)
            .filter(|(a, b)| a != b)
            .count();
        let mut worst = 0_f32;
        let mut sum = 0.;
        for (&p, &q) in surface.vertices.iter().zip(&reference.vertices) {
            let error = Vec3::from(p).distance(q.into()) * 1000.;
            assert!(error.is_finite());
            worst = worst.max(error);
            sum += f64::from(error).powi(2);
        }
        let n = surface.vertices.len();
        let rms = (sum / n as f64).sqrt();
        println!(
            "{name} {n} vertices, {faces} triangle and {polygons} polygon differences, RMS {rms:.8} mm, maximum {worst:.8} mm"
        );
        assert_eq!(ids.len(), reference.polygon_indices.len());
        assert_eq!(faces, 0, "{name}");
        assert_eq!(polygons, 0, "{name}");
        assert!(worst < 0.001, "{name}");
    }
}
