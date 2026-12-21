//! A level-one Catmull-Clark predictor for triangular control meshes. All
//! indexing is page-local. Seams, cropped fans, creases and floating point
//! roundoff are made exact by the caller's coordinate corrections.
//!
//! Use the source evaluation's millimetre units and ordered f32 operations
//! on both targets. The order of terms affects how many corrections remain.

use crate::patches::Face;

type Point = [f32; 3];

// Each interior edge links to the preceding edge of each incident face.
// This lets each endpoint walk its fan directly, without a face lookup.
#[derive(Clone, Copy)]
enum Node {
    Empty,
    Centre,
    Open {
        a: u16,
        b: u16,
        opposite: u16,
        prev: u16,
    },
    Paired {
        a: u16,
        b: u16,
        prev_a: u16,
        prev_b: u16,
    },
    NonManifold(u16, u16),
    Corner {
        first: u16,
        degree: u32,
    },
    End(u16),
    Boundary(u16, u16),
    Pinned,
}

impl Node {
    fn boundary(&mut self, other: u16) {
        *self = match *self {
            Self::Corner { .. } => Self::End(other),
            Self::End(first) => Self::Boundary(first, other),
            _ => Self::Pinned,
        };
    }
}

fn mm(point: Point) -> Point {
    point.map(|x| x * 1000.)
}

fn weighted(a: Point, weight: f32) -> Point {
    a.map(|x| x * weight)
}

fn sum(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

// (A + B + F_left + F_right) / 4 expanded using both face centroids.
// Keep the first face before the second for the ordered f32 prediction.
fn interior_edge(control: &[Point], a: u16, b: u16, c: u16, d: u16) -> Point {
    let opposite = 1. / 12.;
    let endpoint = 0.25 + 2. * opposite;
    let mut edge = sum(
        weighted(mm(control[a as usize]), endpoint),
        weighted(mm(control[b as usize]), endpoint),
    );
    for other in [c, d] {
        edge = sum(edge, weighted(mm(control[other as usize]), opposite));
    }
    edge
}

// Walk the fan in winding order from its first outgoing side. For n
// incident triangles, expanding (F + 2R + (n-3)P) / n gives the two
// weights below. Each neighbour occurs in two adjacent face centres.
fn relaxed(
    control: &[Point],
    nodes: &[Node],
    id: usize,
    first: u16,
    degree: u32,
) -> Result<Point, String> {
    let n = degree as f32;
    let edge = 1. / (n * n);
    let centre = edge * (1. / 3.);
    let mut point = weighted(mm(control[id]), (n - 2.) / n + n * centre);
    let mut side = first;
    for seen in 1..=degree {
        let Node::Paired {
            a,
            b,
            prev_a,
            prev_b,
        } = nodes[side as usize]
        else {
            return Err("Incomplete interior fan".into());
        };
        let (next, prev) = if a as usize == id {
            (b, prev_a)
        } else {
            (a, prev_b)
        };
        point = sum(
            point,
            weighted(mm(control[next as usize]), edge + 2. * centre),
        );
        side = prev;
        if side == first && seen < degree {
            // Disconnected rings sharing a vertex cannot be averaged as a single fan.
            return Ok(mm(control[id]));
        }
    }
    Ok(point)
}

/// Predict positions in metres. Unused vertices stay zero. The only
/// additional scratch is one Node per page vertex.
pub(super) fn generate(
    control: &[Point],
    faces: &[Face],
    count: usize,
) -> Result<Vec<Point>, String> {
    if count != control.len() || count > 65_536 || faces.len() > count {
        return Err("Invalid subdivision dimensions".into());
    }
    let mut nodes = vec![Node::Empty; count];
    let mut points = vec![[0.; 3]; count];
    for face in faces {
        if face.centre as usize >= count || !matches!(nodes[face.centre as usize], Node::Empty) {
            return Err("Invalid or reused face centre".into());
        }
        // Closing an edge reads the opposite control immediately, even
        // when that corner has not yet been visited in the loop below.
        if face.corners.iter().any(|&v| v as usize >= count) {
            return Err("Invalid subdivision side".into());
        }
        nodes[face.centre as usize] = Node::Centre;
        let mut centre = [0.; 3];
        for i in 0..3 {
            let a = face.corners[i];
            let b = face.corners[(i + 1) % 3];
            let prev = face.edges[(i + 2) % 3];
            let v = a as usize;
            let e = face.edges[i] as usize;
            if e >= count || a == b {
                return Err("Invalid subdivision side".into());
            }
            match &mut nodes[v] {
                Node::Empty => {
                    nodes[v] = Node::Corner {
                        first: face.edges[i],
                        degree: 1,
                    };
                }
                Node::Corner { degree, .. } => *degree += 1,
                _ => return Err("Conflicting subdivision corner".into()),
            }
            let opposite = face.corners[(i + 2) % 3];
            nodes[e] = match nodes[e] {
                Node::Empty => Node::Open {
                    a,
                    b,
                    opposite,
                    prev,
                },
                Node::Open {
                    a: x,
                    b: y,
                    opposite: c,
                    prev: prev_a,
                } if x == b && y == a => {
                    points[e] = interior_edge(control, x, y, c, opposite);
                    Node::Paired {
                        a: x,
                        b: y,
                        prev_a,
                        prev_b: prev,
                    }
                }
                Node::Open { a: x, b: y, .. }
                | Node::Paired { a: x, b: y, .. }
                | Node::NonManifold(x, y) => {
                    if !(x == a && y == b || x == b && y == a) {
                        return Err("Inconsistent subdivision edge endpoints".into());
                    }
                    Node::NonManifold(x, y)
                }
                _ => return Err("Conflicting subdivision edge".into()),
            };
            centre = sum(centre, weighted(mm(control[v]), 1. / 3.));
        }
        points[face.centre as usize] = centre;
    }

    // A third incidence invalidates the interior prediction. Overwrite
    // those midpoints and mark all open fans before relaxing any corners.
    for id in 0..count {
        let (a, b) = match nodes[id] {
            Node::Open { a, b, .. } => {
                nodes[a as usize].boundary(b);
                nodes[b as usize].boundary(a);
                (a, b)
            }
            Node::NonManifold(a, b) => {
                nodes[a as usize] = Node::Pinned;
                nodes[b as usize] = Node::Pinned;
                (a, b)
            }
            _ => continue,
        };
        points[id] = weighted(sum(mm(control[a as usize]), mm(control[b as usize])), 0.5);
    }
    for (id, node) in nodes.iter().enumerate() {
        points[id] = match *node {
            Node::Corner { first, degree } => relaxed(control, &nodes, id, first, degree)?,
            Node::Boundary(a, b) => {
                let adjacent = sum(mm(control[a as usize]), mm(control[b as usize]));
                sum(weighted(mm(control[id]), 0.75), weighted(adjacent, 0.125))
            }
            Node::End(_) | Node::Pinned => mm(control[id]),
            _ => continue,
        };
    }
    // Convert all coordinates in one contiguous pass.
    for x in points.as_flattened_mut() {
        *x /= 1000.;
    }
    Ok(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(corners: [u16; 3], edges: [u16; 3], centre: u16) -> Face {
        Face {
            corners,
            edges,
            centre,
            flips: 0,
        }
    }

    fn check(actual: Point, expected: Point) {
        for (x, y) in actual.into_iter().zip(expected) {
            assert!((x - y).abs() <= 1e-6, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn open_triangle_leaves_unreferenced_vertices_empty() {
        let mut cage = [[0.; 3]; 8];
        cage[1] = [0.75, 0., 0.];
        cage[2] = [0., 0.75, 0.];
        let mut f = face([0, 1, 2], [3, 4, 5], 6);
        let p = generate(&cage, &[f], cage.len()).unwrap();
        check(p[0], [0.09375, 0.09375, 0.]);
        check(p[4], [0.375, 0.375, 0.]);
        check(p[6], [0.25, 0.25, 0.]);
        assert_eq!(p[7], [0.; 3]);
        // Alternate diagonals change raster triangles, never control weights.
        f.flips = 7;
        assert_eq!(p, generate(&cage, &[f], cage.len()).unwrap());
    }

    #[test]
    fn closed_tetrahedron_relaxes_vertices_and_shared_edges() {
        let mut cage = [[0.; 3]; 14];
        for (axis, v) in cage[1..4].iter_mut().enumerate() {
            v[axis] = 1.;
        }
        let faces = [
            face([0, 1, 2], [4, 5, 6], 10),
            face([0, 3, 1], [7, 8, 4], 11),
            face([0, 2, 3], [6, 9, 7], 12),
            face([1, 3, 2], [8, 9, 5], 13),
        ];
        let p = generate(&cage, &faces, cage.len()).unwrap();
        check(p[0], [5. / 27.; 3]);
        check(p[1], [4. / 9., 5. / 27., 5. / 27.]);
        check(p[4], [5. / 12., 1. / 12., 1. / 12.]);
        check(p[13], [1. / 3.; 3]);
    }

    #[test]
    fn non_manifold_edges_pin_endpoints_and_do_not_extend_fans() {
        let mut cage = [[0.; 3]; 15];
        cage[0] = [0.5, 0., 0.];
        cage[1] = [0., 1., 0.];
        let faces = [
            face([0, 1, 2], [5, 6, 7], 12),
            face([1, 0, 3], [5, 8, 9], 13),
            face([0, 1, 4], [5, 10, 11], 14),
        ];
        for patch in [&faces[..], &[faces[0], faces[2]]] {
            let p = generate(&cage, patch, cage.len()).unwrap();
            check(p[0], cage[0]);
            check(p[1], cage[1]);
            check(p[5], [0.25, 0.5, 0.]);
        }
    }

    #[test]
    fn disconnected_closed_fans_pin_their_shared_corner() {
        let mut cage = [[0.; 3]; 19];
        cage[0] = [0.5, 0.25, 1.];
        let faces = [
            face([0, 1, 2], [7, 8, 9], 10),
            face([0, 2, 1], [9, 8, 7], 11),
            face([0, 3, 4], [12, 13, 14], 15),
            face([0, 4, 3], [14, 13, 12], 16),
        ];
        let p = generate(&cage, &faces, cage.len()).unwrap();
        assert_eq!(p[0], cage[0]);
        assert_ne!(p[1], cage[1]);
        assert_ne!(p[3], cage[3]);
    }

    #[test]
    fn rejects_bad_ids_conflicting_roles_and_reused_centres() {
        let control = [[0.; 3]; 12];
        let f = face([0, 1, 2], [3, 4, 5], 6);
        assert!(generate(&control, &[f], 8).is_err());
        for invalid in [
            f,
            face([0, 0, 2], [3, 4, 5], 10),
            face([0, 1, 2], [7, 8, 9], 12),
            face([0, 1, 12], [3, 4, 5], 10),
            face([1, 0, 12], [3, 8, 9], 10),
            face([0, 1, 2], [3, 4, 12], 10),
            face([0, 1, 3], [7, 8, 9], 10),
            face([0, 1, 2], [3, 5, 4], 10),
            face([1, 0, 2], [3, 4, 5], 3),
        ] {
            assert!(generate(&control, &[f, invalid], control.len()).is_err());
        }
    }
}
