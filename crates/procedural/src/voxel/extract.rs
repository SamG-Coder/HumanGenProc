//! Uniform surface nets. Each active cell contributes the mean of its
//! edge crossings. Disconnected patches in one cell need separate vertices.
use super::grid::Layout;
use glam::{DVec3, IVec3};

const X: IVec3 = IVec3::X;
const Y: IVec3 = IVec3::Y;
const Z: IVec3 = IVec3::Z;
const CUBE: [IVec3; 8] = [
    IVec3::ZERO,
    X,
    IVec3::new(1, 0, 1),
    Z,
    Y,
    IVec3::new(1, 1, 0),
    IVec3::ONE,
    IVec3::new(0, 1, 1),
];
const EDGES: [[usize; 2]; 12] = [
    [0, 1],
    [1, 2],
    [3, 2],
    [0, 3],
    [4, 5],
    [5, 6],
    [7, 6],
    [4, 7],
    [0, 4],
    [1, 5],
    [2, 6],
    [3, 7],
];

// Connected components of the outside corners, along cube edges. Each
// crossing touches exactly one of these patches. For opposing interior
// corners on a body diagonal use their two isolated patches instead.
fn groups(mut outside: u8) -> [u8; 4] {
    if outside.count_zeros() == 2 {
        let a = (!outside).trailing_zeros() as usize;
        let b = 7 - (!outside).leading_zeros() as usize;
        if (CUBE[a] - CUBE[b]).abs() == IVec3::ONE {
            outside = !outside
        }
    }
    let mut groups = [0u8; 4];
    let mut n = 0;
    while outside != 0 {
        let mut connected = 1 << outside.trailing_zeros();
        loop {
            let before = connected;
            for [a, b] in EDGES {
                let edge = (1 << a) | (1 << b);
                if connected & edge != 0 {
                    connected |= outside & edge
                }
            }
            if connected == before {
                break;
            }
        }
        groups[n] = connected;
        n += 1;
        outside &= !connected;
    }
    // Resolve source traversal ties on opposing cube-face diagonals.
    if n == 2 {
        let [a, b, _, _] = groups;
        let second_first = if a.count_ones() == 1 && b.count_ones() == 1 {
            matches!(
                (a.trailing_zeros(), b.trailing_zeros()),
                (3, 4) | (4, 6) | (3, 5) | (0, 5)
            )
        } else {
            // A three-corner patch has a single opposing corner which
            // is emitted first. A two-corner patch comes before a singleton.
            match (a.count_ones(), b.count_ones()) {
                (3, 1) => true,
                (1, 3) => false,
                (2, 2) => {
                    // Parallel cut edges sweep from high Y for X-directed
                    // pairs, high Z for Y pairs, and low X for Z pairs.
                    let p = CUBE[a.trailing_zeros() as usize];
                    let q = CUBE[7 - a.leading_zeros() as usize];
                    if p.x != q.x {
                        p.y == 0
                    } else if p.y != q.y {
                        p.z == 0
                    } else {
                        p.x == 1
                    }
                }
                _ => b.count_ones() >= a.count_ones(),
            }
        };
        if second_first {
            groups.swap(0, 1)
        }
    } else if n == 3 {
        // The three isolated corners form a negatively oriented triangle
        // around the centre of the cell. Its starting edge depends on parity.
        let [a, b, c, _] = groups.map(|mask| {
            if mask == 0 {
                IVec3::ZERO
            } else {
                CUBE[mask.trailing_zeros() as usize] * 2 - IVec3::ONE
            }
        });
        if a.dot(b.cross(c)) > 0 {
            if a.x * a.y * a.z < 0 {
                groups.swap(0, 1)
            } else {
                groups.swap(1, 2)
            }
        }
    } else if n == 4 {
        // Checkerboards alternate the two inscribed tetrahedra.
        if groups[0] == 1 {
            groups.swap(0, 3);
            groups.swap(2, 3);
        } else {
            groups.swap(1, 2);
        }
    }
    groups
}

// A diagonal pair of inside samples creates a checkerboard on a shared
// cube face. If both cells have only that ambiguity, each must use its
// inside components to keep the two surface sheets separate.
fn checker(outside: u8) -> IVec3 {
    if !matches!(outside.count_zeros(), 2 | 3) {
        return IVec3::ZERO;
    }
    let mut direction = IVec3::ZERO;
    for axis in 0..3 {
        for side in 0..2 {
            let mut corners = IVec3::ZERO;
            let mut count = 0;
            for (index, p) in CUBE.iter().enumerate() {
                if p[axis] == side && outside & (1 << index) == 0 {
                    corners += *p;
                    count += 1;
                }
            }
            if count == 2 && corners[(axis + 1) % 3] == 1 && corners[(axis + 2) % 3] == 1 {
                if direction != IVec3::ZERO {
                    return IVec3::ZERO;
                }
                direction[axis] = 2 * side - 1;
            }
        }
    }
    direction
}

fn mask(inside: [bool; 8]) -> usize {
    inside
        .iter()
        .enumerate()
        .fold(0, |bits, (i, &v)| bits | (usize::from(!v) << i))
}

pub(super) fn extract(
    grid: &Layout,
    field: &[f32],
    dx: f32,
    iso: f32,
) -> (Vec<[f32; 3]>, Vec<[u32; 4]>) {
    let mut active = vec![u32::MAX; grid.len()];
    for (i, &d) in field.iter().enumerate() {
        if d.abs() >= dx {
            continue;
        }
        let p = grid.position(i);
        for corner in CUBE {
            let j = grid.locate(p - corner);
            if j != usize::MAX {
                active[j] = 0
            }
        }
    }
    let topology: [_; 256] = std::array::from_fn(|mask| groups(mask as u8));
    let ambiguities: [_; 256] = std::array::from_fn(|mask| checker(mask as u8));
    let mut points = Vec::new();
    let mut cuts = Vec::new();
    let mut split = Vec::new();
    for (i, id) in active.iter_mut().enumerate() {
        if *id == u32::MAX {
            continue;
        }
        let p = grid.position(i);
        let values = CUBE.map(|corner| {
            field
                .get(grid.locate(p + corner))
                .copied()
                .unwrap_or(field[i])
        });
        let inside = values.map(|d| d < iso);
        let mut outside = mask(inside);
        if outside == 0 || outside == 255 {
            continue;
        }
        *id = points.len() as u32;
        let shift = ambiguities[outside];
        if shift != IVec3::ZERO {
            let other = CUBE.map(|corner| {
                field
                    .get(grid.locate(p + shift + corner))
                    .is_some_and(|&v| v < iso)
            });
            if ambiguities[mask(other)] == -shift {
                outside ^= 255;
            }
        }
        let groups = topology[outside];
        if groups[1] != 0 {
            *id = (1 << 31) | split.len() as u32;
            split.push((points.len() as u32, groups));
        }
        for group in groups {
            if group == 0 {
                break;
            }
            let mut center = DVec3::ZERO;
            let mut count = 0.;
            for [a, b] in EDGES {
                if inside[a] == inside[b] || group & ((1 << a) | (1 << b)) == 0 {
                    continue;
                }
                let start = f64::from(values[a]);
                let t = (f64::from(iso) - start) / (f64::from(values[b]) - start);
                center += CUBE[a].as_dvec3() + (CUBE[b] - CUBE[a]).as_dvec3() * t;
                count += 1.;
            }
            points.push(
                ((p.as_dvec3() + center * (1. / count)) * f64::from(dx))
                    .as_vec3()
                    .to_array(),
            );
        }
        for (axis, index) in [1, 4, 3].into_iter().enumerate() {
            if inside[0] != inside[index] {
                cuts.push((p, axis, inside[0]))
            }
        }
    }
    let mut faces = Vec::with_capacity(cuts.len());
    for (p, axis, inside) in cuts {
        let (a, b) = [(Y, Z), (Z, X), (Y, X)][axis];
        let ids = [p, p - a, p - a - b, p - b].map(|c| {
            let id = active[grid.locate(c)];
            if id < 1 << 31 {
                return id;
            }
            let (start, groups) = split[(id & !(1 << 31)) as usize];
            let local = p - c;
            let edge = EDGES
                .iter()
                .find(|&&[u, v]| CUBE[u] == local && CUBE[v] == local + super::grid::AXES[axis])
                .unwrap();
            let bits = (1 << edge[0]) | (1 << edge[1]);
            start + groups.iter().position(|&g| g & bits != 0).unwrap() as u32
        });
        if inside != (axis == 2) {
            faces.push([ids[3], ids[0], ids[1], ids[2]]);
        } else {
            faces.push([ids[0], ids[3], ids[2], ids[1]]);
        }
    }
    (points, faces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_crossed_edge_belongs_to_one_patch() {
        let mut shared = 0;
        for outside in 1u8..255 {
            if checker(outside) != IVec3::ZERO {
                shared += 1;
            }
            let patches = groups(outside);
            for [a, b] in EDGES {
                if (outside >> a) & 1 == (outside >> b) & 1 {
                    continue;
                }
                let edge = (1 << a) | (1 << b);
                assert_eq!(
                    patches.iter().filter(|&&group| group & edge != 0).count(),
                    1
                );
            }
        }
        assert_eq!(shared, 36);
    }
}
