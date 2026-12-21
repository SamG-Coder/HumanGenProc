use super::*;
use glam::Vec3;
use std::collections::HashMap;

fn closed(mesh: &Surface) {
    let mut edges = HashMap::new();
    for &[a, b, c] in &mesh.triangles {
        let [p, q, r] = [a, b, c].map(|i| Vec3::from(mesh.vertices[i as usize]));
        assert!((q - p).cross(r - p).length_squared() > 0.);
        for (i, j) in [(a, b), (b, c), (c, a)] {
            edges.entry((i.min(j), i.max(j))).or_insert([0; 2])[usize::from(i > j)] += 1;
        }
    }
    assert!(edges.values().all(|&counts| counts == [1, 1]));
}

#[test]
fn plane_preserves_axes_spacing_and_encounter_order() {
    let field = [-1., 3., -1., 3., -1., 3., -1., 3.];
    let mesh = marching_cubes(&field, [2; 3], [-3., 0., 4.], 2.);
    assert_eq!(
        mesh.vertices,
        [
            [-3., 0., 4.5],
            [-3., 2., 4.5],
            [-1., 0., 4.5],
            [-1., 2., 4.5],
        ]
    );
    assert_eq!(mesh.triangles, [[2, 1, 0], [3, 1, 2]]);
}

#[test]
fn streaming_and_dense_sphere_match_including_shared_edges() {
    let shape = [11, 13, 17];
    let centre = Vec3::new(5., 6., 8.);
    let mut samples = Vec::new();
    let mesh = marching_cubes_with(shape, [0.; 3], 1., |[x, y, z]| {
        assert_eq!(samples.len(), (x * shape[1] + y) * shape[2] + z);
        let d = Vec3::new(x as f32, y as f32, z as f32) - centre;
        // Passing through whole grid points exercises collapsed edge welding.
        let value = d.length_squared() - 16.;
        samples.push(value);
        value
    });
    let dense = marching_cubes(&samples, shape, [0.; 3], 1.);
    assert_eq!(mesh.vertices, dense.vertices);
    assert_eq!(mesh.triangles, dense.triangles);
    closed(&mesh);
    assert_eq!(2 * mesh.vertices.len(), mesh.triangles.len() + 4);
    for &face in &mesh.triangles {
        let [p, q, r] = face.map(|i| Vec3::from(mesh.vertices[i as usize]) - centre);
        assert!(p.dot((q - p).cross(r - p)) > 0.);
        assert!((p.length() - 4.).abs() < 0.033);
    }
}

#[test]
fn alternating_face_uses_the_field_magnitudes() {
    for (height, triangles) in [(0.5, 2), (1., 4), (2., 4)] {
        let field = [-1., height, height, -1., -1., -1., -1., -1.];
        let mesh = marching_cubes(&field, [2; 3], [0.; 3], 1.);
        assert_eq!(mesh.vertices.len(), 6);
        assert_eq!(mesh.triangles.len(), triangles);
    }
}

#[test]
fn sparse_cells_match_across_empty_slabs() {
    // Two isolated points use the same y/z locations on nonadjacent slabs.
    // The second component must never inherit the first one's crossing IDs.
    let shape = [10, 4, 5];
    let field = |[x, y, z]: [usize; 3]| {
        if (x == 1 || x == 7) && y == 2 && z == 3 {
            -1.
        } else {
            2.
        }
    };
    let origin = [2., -6., 10.];
    let streamed = marching_cubes_with(shape, origin, 0.68, field);
    let mut cells = Vec::new();
    for x in [0, 1, 6, 7] {
        for y in 1..=2 {
            for z in 2..=3 {
                let values =
                    std::array::from_fn(|i| field([x + (i >> 2), y + (i >> 1 & 1), z + (i & 1)]));
                cells.push(([x, y, z], values));
            }
        }
    }
    let mesh = marching_cubes_active(shape, origin, 0.68, cells);
    assert_eq!(mesh.vertices.len(), 12);
    assert_eq!(mesh.vertices, streamed.vertices);
    assert_eq!(mesh.triangles, streamed.triangles);
    closed(&mesh);
}

#[test]
#[should_panic(expected = "cells must be strictly ordered")]
fn sparse_cells_reject_out_of_order_input() {
    let cells = [([1, 0, 0], [1.; 8]), ([0, 0, 0], [1.; 8])];
    marching_cubes_active([3; 3], [0.; 3], 1., cells);
}

#[test]
fn all_corner_configurations_seal_against_neighbouring_cells() {
    // Surround the eight variable corners with a positive border. Include
    // balanced saddle points as well as both dominant signs.
    for mask in 0..256 {
        for outside in [0.25, 1., 4.] {
            let mesh = marching_cubes_with([4; 3], [0.; 3], 1., |p| {
                if p.iter().any(|&i| i == 0 || i == 3) {
                    return outside;
                }
                let [x, y, z] = p.map(|i| i - 1);
                if mask & (1 << (4 * x + 2 * y + z)) != 0 {
                    outside
                } else {
                    -1.
                }
            });
            closed(&mesh);
        }
    }
}

#[test]
fn no_crossing_is_empty() {
    let mesh = marching_cubes(&[1.; 8], [2; 3], [0.; 3], 1.);
    assert!(mesh.vertices.is_empty() && mesh.triangles.is_empty());
}

#[test]
#[should_panic]
fn rejects_nonfinite_samples() {
    marching_cubes(&[f32::NAN; 8], [2; 3], [0.; 3], 1.);
}

#[test]
fn stationary_slice_decides_a_body_diagonal_connection() {
    for (peak, faces) in [(1., 2), (4., 6)] {
        let samples = [-1., -1., -1., peak, peak, -1., -1., -1.];
        let mesh = marching_cubes(&samples, [2; 3], [0.; 3], 1.);
        assert_eq!(mesh.vertices.len(), 6);
        assert_eq!(mesh.triangles.len(), faces);
    }
}

#[test]
fn checkerboard_separates_components_and_centres_a_single_cycle() {
    let split = [3., -2., -2., 3., -2., 1., 1., -2.];
    let mesh = marching_cubes(&split, [2; 3], [0.; 3], 1.);
    assert_eq!((mesh.vertices.len(), mesh.triangles.len()), (12, 6));

    let joined = [2., -1., -1., 1., -1., 1., 1., -3.];
    let mesh = marching_cubes(&joined, [2; 3], [0.; 3], 1.);
    assert_eq!((mesh.vertices.len(), mesh.triangles.len()), (13, 12));
    // The six unit weights plus the two opposite-corner weights of
    // one half and one third place the centre at (3+1/3)/(6+1/2+1/3).
    let centre = mesh
        .vertices
        .iter()
        .position(|p| *p == [20. / 41.; 3])
        .unwrap();
    assert!(
        mesh.triangles
            .iter()
            .all(|tri| tri.contains(&(centre as u32)))
    );
}
