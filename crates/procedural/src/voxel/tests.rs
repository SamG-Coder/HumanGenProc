use super::*;
use std::collections::HashSet;

#[test]
fn edge_traversal_and_midpoint_weights() {
    let edges = edges(&[[0, 1, 2], [2, 1, 3]]);
    assert_eq!(edges, [[0, 2], [0, 1], [1, 2], [2, 3], [1, 3]]);
    let mut vertices = [[0., 0., 0.], [3., 0., 0.], [0., 3., 0.], [3., 3., 0.]];
    smooth(&mut vertices, &edges, 0.5, 1);
    assert_eq!(vertices[0], [0.375, 0.375, 0.]);
    assert_eq!(vertices[1], [2.5, 0.5, 0.]);
    assert_eq!(vertices[2], [0.5, 2.5, 0.]);
    assert_eq!(vertices[3], [2.625, 2.625, 0.]);
}

#[test]
fn joined_shells_with_and_without_projection() {
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    for x in [-0.43, 0.43] {
        let base = vertices.len() as u32;
        for axis in grid::AXES {
            for sign in [-1., 1.] {
                vertices.push((axis.as_vec3() * sign + Vec3::new(x, 0.11, -0.14)).to_array());
            }
        }
        for i in 0..8 {
            let mut tri = [
                base + (i & 1),
                base + 2 + ((i >> 1) & 1),
                base + 4 + ((i >> 2) & 1),
            ];
            if i.count_ones() % 2 == 0 {
                tri.swap(0, 1)
            }
            faces.push(tri);
        }
    }
    for preserve in [false, true] {
        let (vertices, quads, edges) = remesh(&vertices, &faces, 0.1, preserve);
        assert!(vertices.len() > 100);
        assert_eq!(edges.len(), 2 * quads.len());
        assert_eq!(vertices.len(), quads.len() + 2);
        let mut oriented = HashSet::new();
        for [a, b, c, d] in quads {
            for dir in [[a, b], [b, c], [c, d], [d, a]] {
                assert!(oriented.insert(dir));
            }
        }
        for [a, b] in edges {
            assert!(oriented.contains(&[a, b]) && oriented.contains(&[b, a]));
        }
    }
}
