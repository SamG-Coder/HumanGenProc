//! Ordered surface nets for the PSN 511 implicit surfaces.
//!
//! Interpolation uses the precision of the field. Zero-crossing averages
//! accumulate in double precision before conversion to the study mesh.

use glam::DVec3;

/// Emit one quad around each sign change, grouped by edge direction. The grid
/// is x-major with z contiguous, and must have an exterior margin. Return
/// coordinates in grid space, with vertices sorted by active cell index.
pub(crate) fn surface_nets(dims: [usize; 3], grid: &[f64]) -> (Vec<DVec3>, Vec<[u32; 4]>) {
    extract(dims, grid, |a, b| (a / (a - b)).clamp(1e-4, 1. - 1e-4))
}

/// For single-precision fields, round the interpolant before adding the
/// integer coordinate. Crossing accumulation remains double precision.
pub(crate) fn surface_nets_f32(dims: [usize; 3], grid: &[f32]) -> (Vec<DVec3>, Vec<[u32; 4]>) {
    extract(dims, grid, |a, b| {
        f64::from((a / (a - b)).clamp(1e-4, 1. - 1e-4))
    })
}

fn extract<T: Copy + PartialOrd + From<u8>>(
    dims: [usize; 3],
    grid: &[T],
    interpolate: impl Fn(T, T) -> f64,
) -> (Vec<DVec3>, Vec<[u32; 4]>) {
    let zero = T::from(0);
    let [nx, ny, nz] = dims;
    assert_eq!(nx * ny * nz, grid.len());
    let strides = [ny * nz, nz, 1];
    let cells = dims.map(|n| n - 1);
    let cell_strides = [(ny - 1) * (nz - 1), nz - 1, 1];
    let mut active = vec![0u32; cells.iter().product()];
    let mut quads = Vec::new();
    let mut crossings = Vec::new();

    for axis in 0..3 {
        let j = (axis + 1) % 3;
        let k = (axis + 2) % 3;
        let mut count = dims;
        count[axis] -= 1;
        for x in 0..count[0] {
            for y in 0..count[1] {
                let line = (x * ny + y) * nz;
                for z in 0..count[2] {
                    let a = grid[line + z];
                    let b = grid[line + z + strides[axis]];
                    if (a < zero) == (b < zero) {
                        continue;
                    }
                    let p = [x, y, z];
                    assert!(p[j] > 0 && p[j] < cells[j] && p[k] > 0 && p[k] < cells[k]);
                    let base = x * cell_strides[0] + y * cell_strides[1] + z;
                    let (u, v) = (cell_strides[j], cell_strides[k]);
                    let mut face = [base - u - v, base - v, base, base - u];
                    if a >= zero {
                        face.reverse();
                    }
                    for id in face {
                        active[id] = 1;
                    }
                    let mut hit = DVec3::new(x as f64, y as f64, z as f64);
                    hit[axis] += interpolate(a, b);
                    quads.push(face.map(|id| id as u32));
                    crossings.push(hit);
                }
            }
        }
    }

    let mut size = 0;
    for id in &mut active {
        if *id != 0 {
            *id = size as u32;
            size += 1;
        }
    }
    let mut vertices = vec![DVec3::ZERO; size];
    let mut weights = vec![0u8; size];
    for (quad, hit) in quads.iter_mut().zip(crossings) {
        for corner in quad {
            *corner = active[*corner as usize];
            vertices[*corner as usize] += hit;
            weights[*corner as usize] += 1;
        }
    }
    for (v, n) in vertices.iter_mut().zip(weights) {
        *v /= f64::from(n);
    }
    (vertices, quads)
}
