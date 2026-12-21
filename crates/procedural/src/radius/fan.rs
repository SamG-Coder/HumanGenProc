//! OpenSubdiv evaluates the cap fans using factored single-precision
//! stencils. A direct double-precision limit has the same mathematical
//! surface, but differs by several microns at these high-valence poles.

use glam::Vec3;

// Coefficients for a unit control along an end fan. The first nine
// outputs are the regular bicubic patch around a spoke at level two.
// The tenth is the limit at the adjacent triangle's new face point.
fn basis(width: usize, control: usize) -> [f32; 10] {
    let n = width as f64;
    let unit = |i: usize| if i == control { 1_f64 } else { 0. };
    let polar = unit(0);
    let index = |i: isize| i.rem_euclid(width as isize) as usize;
    let rim = |i| unit(1 + index(i));
    let inner = |i| unit(width + 1 + index(i));
    let tri = |i: isize| (polar + rim(i) + rim(i + 1)) / 3.;
    let quad = |i: isize| (rim(i) + rim(i + 1) + inner(i) + inner(i + 1)) / 4.;
    let spoke = |i: isize| (polar + rim(i) + tri(i - 1) + tri(i)) / 4.;
    let arc = |i: isize| (rim(i) + rim(i + 1) + tri(i) + quad(i)) / 4.;
    let vertex = |i: isize| {
        rim(i) / 2.
            + (polar
                + rim(i - 1)
                + rim(i + 1)
                + inner(i)
                + tri(i - 1)
                + tri(i)
                + quad(i - 1)
                + quad(i))
                / 16.
    };
    let pole = polar * (n - 2. + 1. / 3.) / n
        + if (1..=width).contains(&control) {
            5. / (3. * n * n)
        } else {
            0.
        };
    let center = spoke(0);
    let neighbors = [pole, tri(0), vertex(0), tri(-1)];
    let diagonals = [spoke(1), arc(0), arc(-1), spoke(-1)];
    let f: [_; 4] = std::array::from_fn(|i| {
        (center + neighbors[i] + neighbors[(i + 1) % 4] + diagonals[i]) / 4.
    });
    let e: [_; 4] = std::array::from_fn(|i| (center + neighbors[i] + f[i] + f[(i + 3) % 4]) / 4.);
    let v = center / 2. + (neighbors.iter().sum::<f64>() + f.iter().sum::<f64>()) / 16.;
    let cap =
        (9. * tri(0) + 4. * (spoke(0) + spoke(1) + arc(0)) + pole + vertex(0) + vertex(1)) / 24.;
    [f[3], e[3], f[2], e[0], v, e[2], f[0], e[1], f[1], cap].map(|w| w as f32)
}

// Propagate a unit pole through three levels of the adaptive refinement
// and apply the extraordinary corner limit mask. All radial neighbors
// share the same weight by rotation symmetry.
fn pole_mask(width: usize) -> (f32, f32) {
    let n = width as f32;
    let mut face = 1. / 3.;
    let mut spoke = (1. + 2. * face) / 4.;
    let mut center = (n - 2.) / n + face / n;
    for _ in 0..2 {
        face = (center + 2. * spoke + face) / 4.;
        let mut sum = 0.;
        for weight in [face, spoke] {
            for _ in 0..width {
                sum += weight / (n * n);
            }
        }
        spoke = (center + spoke + 2. * face) / 4.;
        center = center * ((n - 2.) / n) + sum;
    }
    let mut w = center * (n / (n + 5.));
    for weight in [4. * spoke, face] {
        for _ in 0..width {
            w += weight / (n * (n + 5.));
        }
    }
    (w, 14. / (3. * n * (n + 5.)))
}

pub(super) struct Fan {
    points: Vec<Vec3>,
    weights: Vec<[f32; 10]>,
    width: usize,
    distal: bool,
}

impl Fan {
    pub(super) fn new(points: &[glam::DVec3], width: usize, distal: bool) -> Self {
        let top = points.len() - 2;
        let mut local = vec![points[top + usize::from(distal)].as_vec3()];
        for ring in 0..2 {
            for k in 0..width {
                let id = if distal {
                    top - (ring + 1) * width + (1 + width - k) % width
                } else {
                    ring * width + k
                };
                local.push(points[id].as_vec3());
            }
        }
        let weights = (0..local.len()).map(|k| basis(width, k)).collect();
        Self {
            points: local,
            weights,
            width,
            distal,
        }
    }

    pub(super) fn pole(&self) -> Vec3 {
        let (w, r) = pole_mask(self.width);
        let mut p = w * self.points[0];
        for v in &self.points[1..=self.width] {
            p += r * *v;
        }
        p
    }

    pub(super) fn sample(&self, face: usize) -> (Vec3, Vec3) {
        let n = self.width;
        let i = if self.distal { (n - face) % n } else { face };
        let relative = |k: usize| {
            if k == 0 {
                0
            } else {
                1 + (k - 1) / n * n + (k - 1 + n - i) % n
            }
        };
        let mut patch = [Vec3::ZERO; 10];
        let nearby = [1 + (i + n - 1) % n, 1 + i, 1 + (i + 1) % n];
        let first = [
            0,
            nearby[0],
            nearby[1],
            nearby[2],
            n + nearby[0],
            n + nearby[1],
            n + nearby[2],
        ];
        // Start each edge mask with the controls encountered on its first
        // face. The rest of the pole neighborhood follows in fan order.
        for (row, p) in patch.iter_mut().enumerate() {
            let prefix = match row {
                1 => 7,
                3 | 7 => 4,
                4 if self.distal || i == 0 => 7,
                _ => 0,
            };
            let initial = &first[..prefix];
            for &k in initial {
                *p += self.points[k] * self.weights[relative(k)][row];
            }
            for (k, &point) in self.points.iter().enumerate() {
                if !initial.contains(&k) {
                    *p += point * self.weights[relative(k)][row];
                }
            }
        }
        let mut spoke = Vec3::ZERO;
        let b = [1_f32 / 6., 4. / 6., 1. / 6.];
        for k in 0..9 {
            spoke += patch[k] * (b[k / 3] * b[k % 3]);
        }
        (spoke, patch[9])
    }
}
