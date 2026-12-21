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
    let [nx, ny, nz] = std::array::from_fn(|a| end[a] - start[a]);
    let strides = [ny * nz, nz, 1];
    // Each estimated bone is one closed connected surface. Begin on
    // the central column and walk through adjacent cells with mixed
    // signs. Evaluate the corners of those cells and a one-cell halo.
    let mut d = vec![f32::NAN; nx * ny * nz];
    let mut visited = vec![false; d.len()];
    let center = (nx / 2 * ny + ny / 2) * nz;
    let mut pending: Vec<_> = (center..center + nz - 1).collect();
    while let Some(cell) = pending.pop() {
        if visited[cell] {
            continue;
        }
        visited[cell] = true;
        let mut inside = false;
        let mut outside = false;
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
                    inside |= d[id] < 0.;
                    outside |= d[id] >= 0.;
                }
            }
        }
        if inside && outside {
            debug_assert!(
                (0..3).all(|i| {
                    let axis_size = [nx, ny, nz][i];
                    let pos = cell / strides[i] % axis_size;
                    pos > 0 && pos + 2 < axis_size
                }),
                "sampling window clipped the surface"
            );
            for stride in strides {
                pending.push(cell - stride);
                pending.push(cell + stride);
            }
        }
    }
    drop(visited);
    drop(pending);
    resolve_diagonals(&mut d, [nx, ny, nz]);
    nets(bone, d, [nx, ny, nz], start)
}

// Resolve checkerboard signs before building the dual graph. Within each
// iteration the ambiguous tiles are selected from a single sign snapshot.
fn resolve_diagonals(d: &mut [f32], dims: [usize; 3]) {
    let stride = [dims[1] * dims[2], dims[2], 1];
    for _ in 0..6 {
        let sign: Vec<_> = d.iter().map(|&f| f < 0.).collect();
        let mut changed = false;
        for [axis, u, v] in [[0, 1, 2], [1, 0, 2], [2, 0, 1]] {
            for i in 0..dims[axis] {
                for j in 0..dims[u] - 1 {
                    let start = i * stride[axis] + j * stride[u];
                    for k in 0..dims[v] - 1 {
                        let a = start + k * stride[v];
                        let b = a + stride[v];
                        if sign[a] == sign[b] {
                            continue;
                        }
                        let c = a + stride[u];
                        let e = c + stride[v];
                        if sign[a] == sign[e]
                            && sign[b] == sign[c]
                            && [a, b, c, e].iter().all(|&id| d[id].is_finite())
                        {
                            let m = [a, b, c, e]
                                .into_iter()
                                .min_by(|&l, &r| d[l].abs().total_cmp(&d[r].abs()))
                                .unwrap();
                            d[m] = if d[m] >= 0. { -0.02 } else { 0.02 };
                            changed = true;
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
}

fn nets(
    bone: Bone,
    d: Vec<f32>,
    [nx, ny, nz]: [usize; 3],
    start: [usize; 3],
) -> (Vec<Vec3>, Vec<[u32; 4]>) {
    let stride = [ny * nz, nz, 1];
    let edges: [_; 3] = std::array::from_fn(|axis| {
        let (u, v, w) = (stride[axis], stride[(axis + 1) % 3], stride[(axis + 2) % 3]);
        let mut crossings = Vec::new();
        for i in 0..nx - usize::from(axis == 0) {
            for j in 0..ny - usize::from(axis == 1) {
                let row = (i * ny + j) * nz;
                for k in 0..nz - usize::from(axis == 2) {
                    let id = row + k;
                    let (a, b) = (d[id], d[id + u]);
                    if (a < 0.) == (b < 0.) || !a.is_finite() || !b.is_finite() {
                        continue;
                    }
                    let mut pos = Vec3::new(
                        (i + start[0]) as f32,
                        (j + start[1]) as f32,
                        (k + start[2]) as f32,
                    );
                    pos[axis] += a / (a - b);
                    let mut face = [id, id - v, id - v - w, id - w];
                    if a >= 0. {
                        face.reverse();
                    }
                    crossings.push((face, pos));
                }
            }
        }
        crossings
    });
    // The sparse edge list now holds every intersection. Release the field
    // before allocating the dense cell-to-vertex lookup in WebAssembly.
    let count = d.len();
    drop(d);
    let mut idx = vec![u32::MAX; count];
    let mut cells: Vec<(Vec3, u8)> = Vec::new();
    let mut faces = Vec::with_capacity(edges.iter().map(Vec::len).sum());
    for crossings in edges {
        // Accumulate in the same corner order as the four array additions.
        for corner in 0..4 {
            for &(face, at) in &crossings {
                let i = &mut idx[face[corner]];
                if *i == u32::MAX {
                    *i = cells.len() as u32;
                    cells.push((Vec3::ZERO, 0));
                }
                let (p, n) = &mut cells[*i as usize];
                *p += at;
                *n += 1;
            }
        }
        faces.extend(
            crossings
                .into_iter()
                .map(|(face, _)| face.map(|i| i as u32)),
        );
    }
    let mut vertices = Vec::with_capacity(cells.len());
    for index in &mut idx {
        if *index == u32::MAX {
            continue;
        }
        let (p, n) = cells[*index as usize];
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
        *index = vertices.len() as u32;
        vertices.push(ORIGIN + q * STEP);
    }
    for face in &mut faces {
        *face = face.map(|i| idx[i as usize]);
    }
    (vertices, faces)
}
