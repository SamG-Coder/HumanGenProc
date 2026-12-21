//! Dual grid construction from PSN511/model/tarsals.py.
use super::{Bone, field};
use glam::Vec3;

const ORIGIN: Vec3 = Vec3::new(12., -89., -6.);
const STEP: f32 = 0.64;

// Conservative sampling windows, in indices of the original 0.64 mm
// grid. Padding includes the inter-bone blend and clearance distances.
fn window(bone: Bone) -> ([usize; 3], [usize; 3]) {
    match bone {
        Bone::Talus => ([14, 70, 56], [119, 196, 142]),
        Bone::Calcaneus => ([18, 77, 0], [139, 247, 99]),
        Bone::Navicular => ([0, 42, 34], [110, 120, 118]),
        Bone::Cuboid => ([62, 15, 9], [155, 117, 94]),
        Bone::Medial => ([2, 0, 21], [77, 82, 114]),
        Bone::Intermediate => ([34, 13, 35], [97, 83, 108]),
        Bone::Lateral => ([52, 10, 24], [119, 87, 104]),
    }
}

// The clearance is defined against the running minimum *after* applying
// each previous bone's ripple, even when the current bone is mirrored.
fn distance(bone: Bone, at: [usize; 3]) -> f32 {
    let [i, j, k] = at;
    let x = (f64::from(ORIGIN.x) + 0.64 * i as f64) as f32;
    let y = (f64::from(ORIGIN.y) + 0.64 * j as f64) as f32;
    let z = (f64::from(ORIGIN.z) + 0.64 * k as f64) as f32;
    let ripple = 0.12 * (0.59 * x + 0.22 * y).sin() * (0.61 * z - 0.43 * y).cos()
        + 0.056 * (1.51 * x - 0.55 * y + 1.23 * z).cos();
    let p = Vec3::new(x, y, z);
    let mut prior = f32::INFINITY;
    for (other, _) in super::BONES {
        if other == bone {
            break;
        }
        let (lo, hi) = window(other);
        if (0..3).all(|a| lo[a] <= at[a] && at[a] < hi[a]) {
            let d = field::cut(field::distance(other, p), prior - 1.45, 1.9) + ripple;
            prior = prior.min(d);
        }
    }
    field::cut(field::distance(bone, p), prior - 1.45, 1.9) + ripple
}

pub(super) fn sample(bone: Bone) -> (Vec<Vec3>, Vec<[u32; 4]>) {
    let (start, end) = window(bone);
    let dims = std::array::from_fn(|a| end[a] - start[a]);
    let mut d = vec![f32::NAN; dims.iter().product()];
    // Each estimated bone is one closed connected surface. Walk through
    // faces that cross the surface, so the adjacent cell is also mixed.
    // Keep corner values between walks if resolving a checkerboard
    // changes the set of surface cells.
    let mut mixed = trace(bone, start, dims, &mut d);
    for _ in 0..6 {
        if !resolve_diagonals(&mut d, dims, &mixed) {
            break;
        }
        mixed = trace(bone, start, dims, &mut d);
    }
    mixed.sort_unstable();
    nets(bone, d, &mixed, dims, start)
}

fn trace(bone: Bone, start: [usize; 3], [nx, ny, nz]: [usize; 3], d: &mut [f32]) -> Vec<usize> {
    let mut mixed = Vec::new();
    let strides = [ny * nz, nz, 1];
    let mut visited = vec![false; d.len()];
    let center = (nx / 2 * ny + ny / 2) * nz;
    let mut pending: Vec<_> = (center..center + nz - 1).collect();
    visited[center..center + nz - 1].fill(true);
    while let Some(cell) = pending.pop() {
        let mut mask = 0u8;
        for di in [0, strides[0]] {
            for dj in [0, strides[1]] {
                for dk in [0, 1] {
                    let id = cell + di + dj + dk;
                    if d[id].is_nan() {
                        d[id] = distance(
                            bone,
                            [
                                start[0] + id / (ny * nz),
                                start[1] + id / nz % ny,
                                start[2] + id % nz,
                            ],
                        );
                    }
                    mask = (mask << 1) | u8::from(d[id] < 0.);
                }
            }
        }
        if mask == 0 || mask == u8::MAX {
            continue;
        }
        mixed.push(cell);
        debug_assert!(
            (0..3).all(|i| {
                let axis_size = [nx, ny, nz][i];
                let pos = cell / strides[i] % axis_size;
                pos > 0 && pos + 2 < axis_size
            }),
            "sampling window clipped the surface"
        );
        // The bits run from corner (0,0,0) to (1,1,1), z varying fastest.
        // Each mask selects the four corners with x, y or z equal to zero.
        let lower_faces = [0b1111_0000, 0b1100_1100, 0b1010_1010];
        for (stride, lower) in strides.into_iter().zip(lower_faces) {
            for (face, neighbor) in [(lower, cell - stride), (!lower, cell + stride)] {
                if mask & face != 0 && mask & face != face && !visited[neighbor] {
                    visited[neighbor] = true;
                    pending.push(neighbor);
                }
            }
        }
    }
    mixed
}

// Resolve checkerboards from a single sign snapshot. Each candidate
// belongs to the cell whose lower face contains it. Keep the original
// axis-major ordering when deciding which corner to flip.
fn resolve_diagonals(d: &mut [f32], [_, ny, nz]: [usize; 3], mixed: &[usize]) -> bool {
    let stride = [ny * nz, nz, 1];
    let mut tiles = Vec::new();
    for &a in mixed {
        for [axis, u, v] in [[0, 1, 2], [1, 0, 2], [2, 0, 1]] {
            let b = a + stride[v];
            if (d[a] < 0.) == (d[b] < 0.) {
                continue;
            }
            let c = a + stride[u];
            let e = c + stride[v];
            if (d[a] < 0.) == (d[e] < 0.) && (d[b] < 0.) == (d[c] < 0.) {
                let at = [a / stride[0], a / nz % ny, a % nz];
                tiles.push(([axis, at[axis], at[u], at[v]], [a, b, c, e]));
            }
        }
    }
    if tiles.is_empty() {
        return false;
    }
    tiles.sort_unstable_by_key(|&(key, _)| key);
    for (_, corners) in tiles {
        let m = corners
            .into_iter()
            .min_by(|&l, &r| d[l].abs().total_cmp(&d[r].abs()))
            .unwrap();
        d[m] = if d[m] >= 0. { -0.02 } else { 0.02 };
    }
    true
}

fn nets(
    bone: Bone,
    d: Vec<f32>,
    mixed: &[usize],
    [_, ny, nz]: [usize; 3],
    start: [usize; 3],
) -> (Vec<Vec3>, Vec<[u32; 4]>) {
    let stride = [ny * nz, nz, 1];
    let edges: [_; 3] = std::array::from_fn(|axis| {
        let (u, v, w) = (stride[axis], stride[(axis + 1) % 3], stride[(axis + 2) % 3]);
        let mut crossings = Vec::new();
        for &id in mixed {
            let (a, b) = (d[id], d[id + u]);
            if (a < 0.) == (b < 0.) {
                continue;
            }
            let mut pos = Vec3::new(
                (id / stride[0] + start[0]) as f32,
                (id / nz % ny + start[1]) as f32,
                (id % nz + start[2]) as f32,
            );
            pos[axis] += a / (a - b);
            let mut face = [id, id - v, id - v - w, id - w];
            if a >= 0. {
                face.reverse();
            }
            crossings.push((face, pos));
        }
        crossings
    });
    // All four cells incident to a crossing edge are mixed. Give
    // vertices their final grid order before accumulating the crossings.
    // Release the field before allocating the dense lookup in WebAssembly.
    let count = d.len();
    drop(d);
    let mut idx = vec![u32::MAX; count];
    for (i, &cell) in mixed.iter().enumerate() {
        idx[cell] = i as u32;
    }
    let mut cells = vec![(Vec3::ZERO, 0u8); mixed.len()];
    let mut faces = Vec::with_capacity(edges.iter().map(Vec::len).sum());
    for crossings in edges {
        // Accumulate in the same corner order as the four array additions.
        for corner in 0..4 {
            for &(face, at) in &crossings {
                let (p, n) = &mut cells[idx[face[corner]] as usize];
                *p += at;
                *n += 1;
            }
        }
        faces.extend(crossings.into_iter().map(|(face, _)| face.map(|i| idx[i])));
    }
    let mut vertices = Vec::with_capacity(cells.len());
    for (p, n) in cells {
        let mut q = p / f32::from(n);
        if bone == Bone::Talus {
            // Seat only the superior trochlea under the tibial plafond.
            let smooth = |t: f64| {
                let t = t.clamp(0., 1.);
                t * t * (3. - 2. * t)
            };
            let p = ORIGIN.as_dvec3() + (q * STEP).as_dvec3();
            q.z = (q.z as f64
                + (3.06 / 0.64)
                    * smooth((p.z - 60.) / 11.)
                    * smooth((p.x - 41.) / 6.)
                    * smooth((p.y + 22.) / 10.)) as f32;
            q.x = (q.x as f64 - (0.68 / 0.64) * smooth((p.x - 70.) / 7.)) as f32;
        }
        vertices.push(ORIGIN + q * STEP);
    }
    (vertices, faces)
}
