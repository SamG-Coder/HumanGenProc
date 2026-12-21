//! Surface nets in the study grid's (x, y, z) order. Trace the
//! connected surface and retain its crossing edges. A dense 3D grid would dominate peak RAM.

pub(super) struct Grid {
    pub origin: [f64; 3],
    pub step: f64,
    pub size: [usize; 3],
}

pub(super) struct Net {
    pub vertices: Vec<[f32; 3]>,
    pub quads: Vec<[u32; 4]>,
}

struct Crossing {
    index: u32,
    reverse: bool,
    weight: f64,
}

struct Block {
    values: [f64; 64],
    visited: u64,
}

// Sparse 4x4x4 bins avoid both a dense volume and a hash per lookup.
struct Cache {
    ny: usize,
    nz: usize,
    blocks: Vec<Option<Box<Block>>>,
}

impl Cache {
    fn new([nx, ny, nz]: [usize; 3]) -> Self {
        let [nx, ny, nz] = [nx, ny, nz].map(|n| n.div_ceil(4));
        let mut blocks = Vec::new();
        blocks.resize_with(nx * ny * nz, || None);
        Self { ny, nz, blocks }
    }

    #[inline]
    fn entry(&mut self, [x, y, z]: [usize; 3]) -> (&mut Block, usize) {
        let block = ((x / 4) * self.ny + y / 4) * self.nz + z / 4;
        let j = (x % 4) * 16 + (y % 4) * 4 + z % 4;
        let b = self.blocks[block].get_or_insert_with(|| {
            Box::new(Block {
                values: [f64::NAN; 64],
                visited: 0,
            })
        });
        (b, j)
    }

    #[inline]
    fn sample(&mut self, p: [usize; 3], eval: impl FnOnce() -> f64) -> f64 {
        let (b, j) = self.entry(p);
        if b.values[j].is_nan() {
            b.values[j] = eval();
        }
        b.values[j]
    }

    fn enqueue(&mut self, p: [usize; 3], pending: &mut Vec<[usize; 3]>) {
        let (b, j) = self.entry(p);
        let bit = 1 << j;
        if b.visited & bit == 0 {
            pending.push(p);
            b.visited |= bit;
        }
    }
}

fn blur(cache: &mut Cache, [x, y, z]: [usize; 3], field: &impl Fn([usize; 3]) -> f64) -> f64 {
    // RF uses a separable [1 2 1]/4 filter. Keep its x,y,z sequence,
    // caching the original samples shared between adjacent stencils.
    let mut smooth_z = |k| {
        let mut smooth_y = |j| {
            let mut raw = |i| cache.sample([i, j, k], || field([i, j, k]));
            (raw(x - 1) + raw(x + 1) + 2. * raw(x)) * 0.25
        };
        (smooth_y(y - 1) + smooth_y(y + 1) + 2. * smooth_y(y)) * 0.25
    };
    (smooth_z(z - 1) + smooth_z(z + 1) + 2. * smooth_z(z)) * 0.25
}

impl Grid {
    // np.arange(..., dtype='f') derives the increment by subtracting
    // its first two rounded coordinates, separately on each axis.
    pub fn axis(&self, axis: usize) -> Vec<f32> {
        let a = self.origin[axis] as f32;
        let h = (self.origin[axis] + self.step) as f32 - a;
        (0..self.size[axis]).map(|i| a + h * i as f32).collect()
    }

    pub fn build<const RIGHT: bool>(&self, field: impl Fn(f32, f32, usize) -> f64) -> Net {
        let [nx, ny, nz] = self.size;
        let xs = self.axis(0);
        let ys = self.axis(1);
        let field = |[i, j, k]: [usize; 3]| field(xs[i], ys[j], k);
        let mut raw = RIGHT.then(|| Cache::new(self.size));
        let mut eval = |p| match &mut raw {
            Some(cache) => blur(cache, p, &field),
            None => field(p),
        };
        // Each femur has one connected surface. Find the shaft on the
        // middle section, then follow only faces with a sign change.
        let mut samples = Cache::new(self.size);
        let mut pending = Vec::new();
        let x = nx / 2;
        let z = nz / 2;
        let y = (1..ny - 1)
            .find(|&j| eval([x, j, z]) < 0.)
            .expect("shaft at mid-height");
        samples.enqueue([x, y - 1, z], &mut pending);
        let mut axes: [Vec<Crossing>; 3] = std::array::from_fn(|_| Vec::new());
        while let Some(cell @ [x, y, z]) = pending.pop() {
            let mut mask = 0u8;
            let values: [f64; 8] = std::array::from_fn(|i| {
                let p = [x + (i >> 2), y + ((i >> 1) & 1), z + (i & 1)];
                let value = samples.sample(p, || eval(p));
                mask |= u8::from(value < 0.) << i;
                value
            });
            let index = ((x * ny + y) * nz + z) as u32;
            let s = values[0];
            for (axis, low) in [0x0f_u8, 0x33, 0x55].into_iter().enumerate() {
                let t = values[4 >> axis];
                if (s < 0.) != (t < 0.) {
                    let weight = if RIGHT {
                        s / (s - t)
                    } else {
                        f64::from(s as f32 / (s as f32 - t as f32))
                    };
                    axes[axis].push(Crossing {
                        index,
                        weight,
                        reverse: (s > 0.) != RIGHT,
                    });
                }
                for (face, positive) in [(low, false), (!low, true)] {
                    if mask & face != 0 && mask & face != face {
                        let mut neighbor = cell;
                        if positive {
                            neighbor[axis] += 1;
                        } else {
                            neighbor[axis] -= 1;
                        }
                        samples.enqueue(neighbor, &mut pending);
                    }
                }
            }
        }
        drop(samples);
        drop(raw);
        for edges in &mut axes {
            edges.sort_unstable_by_key(|e| e.index);
        }
        self.assemble(RIGHT, axes)
    }

    fn assemble(&self, right: bool, axes: [Vec<Crossing>; 3]) -> Net {
        let [_, ny, nz] = self.size;
        let strides = [(ny * nz) as u32, nz as u32, 1];
        let count = axes.iter().map(Vec::len).sum::<usize>();
        let mut quads = vec![[0; 4]; count];
        let mut cells = Vec::with_capacity(4 * count);
        let mut start = 0;
        for (axis, edges) in axes.iter().enumerate() {
            let u = strides[(axis + 1) % 3];
            let v = strides[(axis + 2) % 3];
            for (i, edge) in edges.iter().enumerate() {
                for (corner, offset) in [0, u, u + v, v].into_iter().enumerate() {
                    cells.push((edge.index - offset, ((start + i) * 4 + corner) as u32));
                }
            }
            start += edges.len();
        }
        // Compact the active cells in lexicographic order, as for the
        // unique flattened grid indices in LF and the mask prefix in RF.
        cells.sort_unstable_by_key(|&(cell, _)| cell);
        let mut last = None;
        let mut n = 0;
        for (key, corner) in cells {
            if last != Some(key) {
                n += 1;
                last = Some(key);
            }
            quads[corner as usize / 4][corner as usize % 4] = n - 1;
        }
        let mut sums = vec![[0.; 3]; n as usize];
        let mut counts = vec![0u8; n as usize];
        let mut start = 0;
        for (axis, edges) in axes.into_iter().enumerate() {
            // RF accumulates each corner across the grid, rounding every
            // addition to f32. LF sums crossings in edge order at f64.
            let faces = &mut quads[start..start + edges.len()];
            let mut deposit = |edge: &Crossing, id: u32| {
                let pos = [
                    edge.index / strides[0],
                    edge.index / strides[1] % ny as u32,
                    edge.index % nz as u32,
                ];
                counts[id as usize] += 1;
                for (d, &p) in pos.iter().enumerate() {
                    let c = f64::from(p) + if d == axis { edge.weight } else { 0. };
                    let s = &mut sums[id as usize][d];
                    *s += c;
                    if right {
                        *s = f64::from(*s as f32);
                    }
                }
            };
            if right {
                for corner in 0..4 {
                    for (e, q) in edges.iter().zip(faces.iter()) {
                        deposit(e, q[corner]);
                    }
                }
            }
            for (edge, face) in edges.iter().zip(faces.iter_mut()) {
                if !right {
                    for &id in face.iter() {
                        deposit(edge, id);
                    }
                }
                if edge.reverse {
                    face.reverse();
                }
            }
            start += edges.len();
        }
        for (xyz, n) in sums.iter_mut().zip(counts) {
            for (i, c) in xyz.iter_mut().enumerate() {
                *c = self.origin[i]
                    + if right {
                        f64::from(self.step as f32 * *c as f32 / f32::from(n))
                    } else {
                        self.step * (*c / f64::from(n))
                    };
            }
            if right {
                xyz[0] = -xyz[0];
            }
        }
        if !right {
            let (lo, hi) = sums
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(p[2]), hi.max(p[2]))
                });
            for p in &mut sums {
                p[2] = 456. + 473. * (p[2] - lo) / (hi - lo);
            }
        }
        let vertices = sums.into_iter().map(|p| p.map(|v| v as f32)).collect();
        Net { vertices, quads }
    }
}
