//! Connected zero contours for the closed, single-shell PSN511 fields.
//! Only cells touching the contour need all eight field evaluations.
//! Extraction still follows the original dense grid's traversal order.

use crate::{Surface, isosurface};
use std::collections::{HashMap, HashSet};

/// As [isosurface::marching_cubes_with] for one connected zero contour
/// strictly inside the grid. The solid must have at least one non-positive
/// sample on the middle z plane and positive values along the grid boundary.
/// `field` must depend only on the supplied lattice position.
pub fn marching_cubes_with(
    shape: [usize; 3],
    origin: [f64; 3],
    spacing: f64,
    mut field: impl FnMut([usize; 3]) -> f32,
) -> Surface {
    let [nx, ny, nz] = shape;
    assert!(nx >= 3 && ny >= 3 && nz >= 3);
    let plane = ny.checked_mul(nz).expect("grid too large");
    nx.checked_mul(plane).expect("grid too large");
    let coords = |i: usize| [i / plane, i / nz % ny, i % nz];
    let mut samples = HashMap::new();
    let mut sample = |i: usize| {
        *samples.entry(i).or_insert_with(|| {
            let value = field(coords(i));
            assert!(value.is_finite());
            value
        })
    };

    // Start on a transverse section. At the first inside point the cell
    // just before it contains a crossing. Try the middle column first.
    let first = std::iter::once(nx / 2)
        .chain((1..nx - 1).filter(|&x| x != nx / 2))
        .find_map(|x| {
            let base = x * plane + nz / 2;
            (1..ny - 1)
                .map(|y| base + y * nz)
                .find(|&i| sample(i) <= 0.)
                .map(|i| i - nz)
        })
        .expect("the central section must intersect the solid");

    let mut pending = vec![first];
    let mut seen = HashSet::from([first]);
    let mut cells = Vec::new();
    let offsets = [
        0,
        1,
        nz,
        nz + 1,
        plane,
        plane + 1,
        plane + nz,
        plane + nz + 1,
    ];
    while let Some(i) = pending.pop() {
        let values = offsets.map(|delta| sample(i + delta));
        let mut mask = 0u8;
        for (corner, value) in values.iter().enumerate() {
            mask |= u8::from(*value > 0.) << corner;
        }
        cells.push((i, values));

        // Cross to a neighbouring cell precisely when their common face
        // has corners of both signs. Bits of a corner index are x, y, z.
        let pos = coords(i);
        let crosses = |face: u8| mask & face != 0 && mask & face != face;
        for (axis, stride, low) in [(0, plane, 0x0fu8), (1, nz, 0x33), (2, 1, 0x55)] {
            if crosses(low) {
                assert!(pos[axis] > 0, "surface touches lower grid boundary");
                if seen.insert(i - stride) {
                    pending.push(i - stride);
                }
            }
            if crosses(!low) {
                assert!(
                    pos[axis] + 2 < shape[axis],
                    "surface touches upper grid boundary"
                );
                if seen.insert(i + stride) {
                    pending.push(i + stride);
                }
            }
        }
    }
    drop(samples);
    drop(seen);
    cells.sort_unstable_by_key(|&(i, _)| i);
    let ordered = cells.into_iter().map(|(i, values)| (coords(i), values));
    isosurface::marching_cubes_active(shape, origin, spacing, ordered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn torus_matches_dense_order_and_crossings() {
        let shape = [51, 47, 41];
        let origin = [-2., 1.5, -1.];
        let field = |[i, j, k]: [usize; 3]| {
            let x = i as f32 - 25.;
            let y = j as f32 - 23.;
            let z = k as f32 - 20.;
            ((x * x + y * y).sqrt() - 12.3).powi(2) + z * z - 4.7 * 4.7
        };
        let dense = isosurface::marching_cubes_with(shape, origin, 0.6, field);
        let mut count = 0;
        let traced = marching_cubes_with(shape, origin, 0.6, |p| {
            count += 1;
            field(p)
        });
        assert!(count < shape.iter().product::<usize>() / 5);
        assert!(!traced.vertices.is_empty());
        assert_eq!(dense.vertices, traced.vertices);
        assert_eq!(dense.triangles, traced.triangles);
    }

    #[test]
    fn offset_sphere_with_exact_grid_crossings() {
        // The centre column misses this sphere. Its axis intercepts are
        // exact zero samples, so several cut edges meet at the same point.
        let field = |[i, j, k]: [usize; 3]| {
            (i as f32 - 5.).powi(2) + (j as f32 - 8.).powi(2) + (k as f32 - 8.).powi(2) - 16.
        };
        let shape = [25, 17, 17];
        let dense = isosurface::marching_cubes_with(shape, [0.; 3], 1., field);
        let traced = marching_cubes_with(shape, [0.; 3], 1., field);
        assert_eq!(dense.vertices, traced.vertices);
        assert_eq!(dense.triangles, traced.triangles);
    }
}
