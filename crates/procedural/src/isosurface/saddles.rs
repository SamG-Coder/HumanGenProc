//! Triangulation of ambiguous cube configurations in local coordinates.
//! Each bit in a decision records which diagonal connects across one
//! alternating bilinear face. Surface extraction applies cube symmetries.

use super::topology::{Patch, dominates};

pub(super) fn triangulate(
    pattern: u8,
    v: [f64; 8],
    origin: u8,
    inverted: bool,
    aligned: bool,
) -> Patch {
    let face = |a: usize, b: usize, c: usize, d: usize| dominates(v[a], v[b], v[c], v[d]) as u8;
    match pattern {
        6 => match (face(1, 3, 2, 0), origin) {
            (0, _) => Patch::new(&[[5, 9, 0], [1, 4, 10]]),
            (_, 3) => Patch::new(&[[10, 0, 4], [10, 9, 0], [5, 9, 10], [5, 10, 1]]),
            _ => Patch::new(&[[10, 0, 4], [10, 9, 0], [10, 1, 5], [9, 10, 5]]),
        },
        22 => {
            let flags = face(1, 0, 2, 3) | face(1, 0, 4, 5) << 1 | face(2, 0, 4, 6) << 2;
            match flags {
                0 => Patch::new(&[[8, 2, 6], [9, 0, 5], [10, 1, 4]]),
                1 => {
                    let isolated = if origin == 3 { [2, 6, 8] } else { [8, 2, 6] };
                    Patch::new(&[isolated, [4, 9, 0], [9, 4, 10], [9, 10, 5], [1, 5, 10]])
                }
                2 => {
                    let isolated = if origin == 6 { [10, 1, 4] } else { [1, 4, 10] };
                    Patch::new(&[isolated, [8, 0, 6], [5, 6, 0], [6, 5, 2], [9, 2, 5]])
                }
                3 => Patch::ring(&[6, 2, 9, 5, 1, 10, 4, 0, 8], true),
                4 => {
                    let isolated = if origin == 5 { [9, 0, 5] } else { [0, 5, 9] };
                    Patch::new(&[isolated, [1, 6, 10], [6, 1, 2], [4, 2, 1], [2, 4, 8]])
                }
                5 => Patch::ring(&[2, 6, 10, 1, 5, 9, 0, 4, 8], false),
                6 => Patch::ring(&[5, 9, 2, 6, 10, 1, 4, 8, 0], false),
                // When all three diagonals join, inspect the plane through
                // the crossing on edge 0. On an exact saddle, rounding can
                // place a second crossing just inside this plane.
                _ if !inverted && third_diagonal(v) => Patch::new(&[
                    [8, 6, 10],
                    [6, 8, 2],
                    [9, 2, 8],
                    [0, 9, 8],
                    [9, 0, 5],
                    [4, 5, 0],
                    [5, 4, 1],
                    [10, 1, 4],
                    [8, 10, 4],
                ]),
                _ => Patch::new(&[[1, 6, 10], [6, 1, 9], [5, 9, 1], [6, 9, 2], [8, 0, 4]]),
            }
        }
        24 => {
            // Body diagonal. At the stationary slice of the bilinear
            // determinant, test the two opposing corners for a bridge.
            let joined = stationary(v).map_or(inverted, |[a, b, c, d]| {
                if inverted {
                    a < 0. && d < 0.
                } else {
                    let det = a * d - b * c;
                    // Resolve a zero determinant on the original yz diagonal.
                    let connected = if matches!(origin, 0 | 3) {
                        det >= f64::EPSILON
                    } else {
                        det > -f64::EPSILON
                    };
                    a > 0. && d > 0. && connected
                }
            });
            if joined {
                Patch::new(&[
                    [11, 6, 1],
                    [6, 11, 2],
                    [5, 2, 11],
                    [2, 5, 8],
                    [1, 8, 5],
                    [8, 1, 6],
                ])
            } else {
                match origin {
                    1 => Patch::new(&[[8, 2, 6], [5, 1, 11]]),
                    3 => Patch::new(&[[1, 11, 5], [6, 8, 2]]),
                    _ => Patch::new(&[[5, 1, 11], [8, 2, 6]]),
                }
            }
        }
        25 => {
            if face(0, 1, 3, 2) == 0 {
                // A reflected reference edge can run from the isolated
                // negative corner toward its positive neighbour.
                if inverted && !aligned && origin >= 4 {
                    let t = crossing(v[3], v[1]);
                    if negative(v[2], v[0], t) && negative(v[6], v[4], t) {
                        return Patch::new(&[
                            [2, 12, 0],
                            [2, 5, 12],
                            [5, 2, 11],
                            [6, 11, 2],
                            [11, 6, 1],
                            [12, 1, 6],
                            [6, 4, 12],
                            [12, 4, 0],
                            [5, 1, 12],
                        ]);
                    }
                }
                Patch::new(&[[5, 1, 11], [6, 0, 2], [0, 6, 4]])
            } else {
                Patch::new(&[[2, 5, 0], [5, 2, 11], [6, 11, 2], [11, 6, 1], [4, 1, 6]])
            }
        }
        30 => match face(1, 0, 4, 5) | face(2, 0, 4, 6) << 1 {
            0 => Patch::new(&[[2, 6, 8], [10, 0, 4], [0, 10, 9], [11, 9, 10]]),
            1 => Patch::ring(&[6, 8, 0, 4, 10, 11, 9, 2], false),
            2 => Patch::ring(&[9, 11, 10, 6, 2, 8, 4, 0], true),
            _ => Patch::new(&[[0, 4, 8], [10, 2, 6], [2, 10, 9], [11, 9, 10]]),
        },
        60 => match face(2, 0, 4, 6) | face(3, 1, 5, 7) << 1 {
            0 => {
                // The parallel occupied edges run along local z.
                let slices = [0, 2, 4, 6, 1, 3, 5, 7].map(|i| v[i]);
                if stationary(slices).is_some_and(|[a, b, c, d]| dominates(b, a, c, d)) {
                    Patch::new(&[
                        [6, 8, 4],
                        [10, 6, 4],
                        [6, 10, 11],
                        [6, 11, 7],
                        [9, 7, 11],
                        [5, 9, 11],
                        [9, 5, 4],
                        [9, 4, 8],
                    ])
                } else {
                    Patch::new(&[[6, 9, 7], [9, 6, 8], [11, 5, 10], [4, 10, 5]])
                }
            }
            1 => Patch::ring(&[6, 10, 11, 5, 4, 8, 9, 7], false),
            2 => Patch::ring(&[7, 11, 10, 4, 5, 9, 8, 6], true),
            _ if aligned => Patch::new(&[[6, 11, 7], [11, 6, 10], [9, 5, 8], [4, 8, 5]]),
            _ => Patch::new(&[[4, 9, 5], [9, 4, 8], [11, 7, 10], [6, 10, 7]]),
        },
        _ => unreachable!(),
    }
}

fn third_diagonal(v: [f64; 8]) -> bool {
    let t = crossing(v[0], v[1]);
    negative(v[2], v[3], t) || negative(v[4], v[5], t)
}

fn crossing(a: f64, b: f64) -> f64 {
    a / (a - b + f64::EPSILON)
}

fn negative(a: f64, b: f64, t: f64) -> bool {
    a + (b - a) * t < 0.
}

// Along the sweep between two opposite squares, the four corner values
// vary linearly. Their 2x2 determinant is quadratic, with at most one
// interior stationary point.
fn stationary(v: [f64; 8]) -> Option<[f64; 4]> {
    let [a, b, c, d, e, f, g, h] = v;
    let [da, db, dc, dd] = [e - a, f - b, g - c, h - d];
    let quadratic = da * dd - db * dc;
    let linear = a * dd + d * da - b * dc - c * db;
    let t = -linear / (2. * quadratic + f64::EPSILON);
    (0.0..=1.)
        .contains(&t)
        .then_some([a + t * da, b + t * db, c + t * dc, d + t * dd])
}
