//! Edge crossing centroids in the axis and corner order of cervical.py.
//! The reference has a single connected outer surface, so we can visit
//! mixed cells starting at the body instead of evaluating the entire box.
use super::cervical::{Cervical, Column};

const ORIGIN: [f64; 3] = [-38., -14., -18.];

struct Sample {
    raw: f64,
    filtered: f64,
    visited: bool,
}

struct Grid<'a> {
    level: &'a Cervical,
    axes: [Vec<f32>; 3],
    strides: [usize; 3],
    columns: Vec<Option<Column>>,
    lookup: Vec<u32>,
    samples: Vec<Sample>,
    smooth: bool,
}

impl<'a> Grid<'a> {
    fn new(level: &'a Cervical, smooth: bool) -> Self {
        let upper = [38., level.tip + 7., 16.];
        let axes: [Vec<f32>; 3] = std::array::from_fn(|a| {
            // NumPy arange computes a separate f32 step for each offset.
            let count = ((upper[a] - ORIGIN[a]) / level.step).ceil() as usize;
            let first = ORIGIN[a] as f32;
            let step = (ORIGIN[a] + level.step) as f32 - first;
            (0..count).map(|k| first + k as f32 * step).collect()
        });
        let [nx, ny, nz] = axes.each_ref().map(Vec::len);
        Self {
            level,
            axes,
            strides: [ny * nz, nz, 1],
            smooth,
            columns: std::iter::repeat_with(|| None).take(nx * ny).collect(),
            lookup: vec![u32::MAX; nx * ny * nz],
            samples: Vec::new(),
        }
    }

    fn index(&mut self, id: usize) -> usize {
        let addr = self.lookup[id];
        if addr != u32::MAX {
            return addr as usize;
        }
        let [sx, sy, _] = self.strides;
        let column = &mut self.columns[id / sy];
        let c = column.get_or_insert_with(|| {
            self.level
                .column(self.axes[0][id / sx], self.axes[1][id % sx / sy])
        });
        let raw = c.at(self.axes[2][id % sy]);
        let index = self.samples.len();
        self.samples.push(Sample {
            raw,
            filtered: f64::NAN,
            visited: false,
        });
        self.lookup[id] = index as u32;
        index
    }

    fn value(&mut self, id: usize) -> f64 {
        let index = self.index(id);
        let at = &self.samples[index];
        if !at.filtered.is_nan() {
            return at.filtered;
        }
        let raw = at.raw;
        let v = if self.smooth {
            let mut sum = 0.;
            for step in self.strides {
                for p in [id + step, id - step] {
                    let other = self.index(p);
                    sum += self.samples[other].raw;
                }
            }
            0.64 * raw + 0.06 * sum
        } else {
            raw
        };
        self.samples[index].filtered = v;
        v
    }

    fn sample(&mut self) {
        let [sx, sy, _] = self.strides;
        let center = self.axes[0].len() / 2 * sx + self.axes[1].len() / 5 * sy;
        let mut pending: Vec<_> = (center + 1..center + sy - 2).collect();
        while let Some(cell) = pending.pop() {
            let v = self.index(cell);
            if self.samples[v].visited {
                continue;
            }
            self.samples[v].visited = true;
            let mut inside = false;
            let mut outside = false;
            for d in [0, 1, sy, sy + 1, sx, sx + 1, sx + sy, sx + sy + 1] {
                let value = self.value(cell + d);
                inside |= value < 0.;
                outside |= value >= 0.;
            }
            if inside && outside {
                for step in self.strides {
                    pending.push(cell - step);
                    pending.push(cell + step);
                }
            }
        }
        self.columns = Vec::new();
    }

    fn get(&self, id: usize) -> f64 {
        self.samples
            .get(self.lookup[id] as usize)
            .map_or(f64::NAN, |p| p.filtered)
    }

    // Find all ambiguous squares on an axis before modifying any samples.
    // A previous square may have resolved another one in the same pass.
    fn resolve(&mut self, active: &[usize]) {
        let mut tiles = Vec::new();
        for _ in 0..12 {
            let mut changed = false;
            for axis in 0..3 {
                let u = self.strides[(axis + 1) % 3];
                let v = self.strides[(axis + 2) % 3];
                for &id in active {
                    let a = self.get(id);
                    if a * self.get(id + u) < 0.
                        && a * self.get(id + v) < 0.
                        && a * self.get(id + u + v) > 0.
                    {
                        tiles.push([id, id + u, id + v, id + u + v]);
                    }
                }
                for square in tiles.drain(..) {
                    let [a, b, c, d] = square.map(|id| self.get(id));
                    if a * b < 0. && a * c < 0. && a * d > 0. {
                        let id = square
                            .into_iter()
                            .min_by(|&p, &q| self.get(p).abs().total_cmp(&self.get(q).abs()))
                            .unwrap();
                        let sample = &mut self.samples[self.lookup[id] as usize];
                        sample.filtered = -0.004_f64.copysign(sample.filtered);
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }

    fn extract(mut self) -> (Vec<[f32; 3]>, Vec<[u32; 4]>) {
        self.sample();
        let active: Vec<_> = self
            .lookup
            .iter()
            .enumerate()
            .filter_map(|(i, &idx)| {
                (idx != u32::MAX && self.samples[idx as usize].filtered.is_finite()).then_some(i)
            })
            .collect();
        self.resolve(&active);

        let [sx, sy, _] = self.strides;
        let mut cells = vec![[0f32; 4]; self.samples.len()];
        let mut quads = Vec::new();
        for axis in 0..3 {
            let u = self.strides[(axis + 1) % 3];
            let v = self.strides[(axis + 2) % 3];
            let mut crossings = Vec::new();
            for &id in &active {
                let a = self.get(id);
                let b = self.get(id + self.strides[axis]);
                if !b.is_finite() || (a < 0.) == (b < 0.) {
                    continue;
                }
                let mut point = [id / sx, id % sx / sy, id % sy].map(|x| x as f64);
                point[axis] += a / (a - b);
                let corners = [id, id - u, id - u - v, id - v];
                crossings.push((corners, point));
                let mut face = corners.map(|x| x as u32);
                if a > 0. {
                    face.reverse();
                }
                quads.push(face);
            }
            for k in 0..4 {
                for &(face, point) in &crossings {
                    let cell = &mut cells[self.lookup[face[k]] as usize];
                    for j in 0..3 {
                        cell[j] = (cell[j] as f64 + point[j]) as f32;
                    }
                    cell[3] += 1.;
                }
            }
        }

        let mut origin = ORIGIN;
        origin[1] += self.level.y0;
        origin[2] += self.level.z0;
        let mut vertices = Vec::with_capacity(quads.len());
        for &id in &active {
            let cell = cells[self.lookup[id] as usize];
            if cell[3] > 0. {
                self.lookup[id] = vertices.len() as u32;
                vertices.push(std::array::from_fn(|j| {
                    (f64::from(cell[j] / cell[3] * self.level.step as f32) + origin[j]) as f32
                }));
            }
        }
        for face in &mut quads {
            *face = face.map(|id| self.lookup[id as usize]);
        }
        (vertices, quads)
    }
}

pub(super) fn build(i: usize) -> (Vec<[f32; 3]>, Vec<[u32; 4]>) {
    Grid::new(&Cervical::new(i), i >= 2).extract()
}
