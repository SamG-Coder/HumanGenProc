//! Principal sections of the root and crown lofts. Distances and radii are
//! positive in both arches. Local height increases towards the crown.
use super::{Tooth, cubic};
use glam::DVec4;
use std::f64::consts::PI;

#[derive(Clone, Copy)]
pub(super) struct Section {
    pub cx: f32,
    pub cy: f32,
    pub rx: f32,
    pub ry: f32,
}

// Height, half width, front, back, horizontal centre.
type Row = [f64; 5];

/// Monotone cubic Hermite interpolation with secants at the endpoints and
/// a weighted harmonic mean at interior stations.
fn profile(rows: &[(f64, DVec4)], query: f64) -> DVec4 {
    let last = rows.len() - 1;
    let t = query.clamp(rows[0].0, rows[last].0);
    let step = |k: usize| rows[k + 1].0 - rows[k].0;
    let secant = |k: usize| (rows[k + 1].1 - rows[k].1) / step(k);
    let slope = |k: usize| {
        if k == 0 {
            return secant(0);
        }
        if k == last {
            return secant(k - 1);
        }
        let a = 2. * step(k) + step(k - 1);
        let b = step(k) + 2. * step(k - 1);
        let d0 = secant(k - 1);
        let d1 = secant(k);
        DVec4::from_array(std::array::from_fn(|i| {
            if d0[i] * d1[i] > 0. {
                (a + b) * d0[i] * d1[i] / (a * d1[i] + b * d0[i])
            } else {
                0.
            }
        }))
    };
    let j = (rows.partition_point(|r| r.0 <= t) - 1).min(last - 1);
    let h = step(j);
    let u = (t - rows[j].0) / h;
    rows[j].1
        + (rows[j + 1].1 - rows[j].1) * cubic(u)
        + h * u * (1. - u) * ((1. - u) * slope(j) - u * slope(j + 1))
}

fn sample(rows: &[Row], levels: &[f32]) -> Vec<Section> {
    let controls: Vec<_> = rows
        .iter()
        .map(|&[z, a, front, back, cx]| {
            (
                z,
                DVec4::new(a, (front + back) * 0.5, (back - front) * 0.5, cx),
            )
        })
        .collect();
    // Sample the four intersections with the principal axes at the exact
    // twelve axial steps of the source's sixteen-sided loft.
    let steps = 12;
    let mut rings = Vec::with_capacity((rows.len() - 1) * steps + 1);
    let ring = |z: f64| {
        let [rx, cy, ry, cx] = profile(&controls, z).to_array();
        (z, DVec4::new(cx + rx, cx - rx, cy - ry, cy + ry))
    };
    for pair in controls.windows(2) {
        let delta = (pair[1].0 - pair[0].0) / steps as f64;
        for j in 0..steps {
            rings.push(ring(pair[0].0 + delta * j as f64));
        }
    }
    rings.push(ring(controls.last().unwrap().0));
    levels
        .iter()
        .map(|&height| {
            let z = f64::from(height);
            let i = rings.partition_point(|r| r.0 <= z);
            let points = if i == 0 {
                rings[0].1
            } else if i == rings.len() {
                rings[i - 1].1
            } else {
                let (z0, p) = rings[i - 1];
                let (z1, q) = rings[i];
                p + (q - p) / (z1 - z0) * (z - z0)
            };
            let [r, l, f, b] = points.as_vec4().to_array();
            Section {
                cx: (r + l) * 0.5,
                cy: (f + b) * 0.5,
                rx: (r - l) * 0.5,
                ry: (b - f) * 0.5,
            }
        })
        .collect()
}

pub(super) struct Profiles {
    pub trunk: Vec<Section>,
    pub roots: Vec<Vec<Section>>,
    pub collar: Vec<f32>,
    pub base: f64,
}

impl Tooth {
    pub(super) fn profiles(&self, levels: &[f32]) -> Profiles {
        let multiple = self.apices.len() > 1;
        let mut rows = if multiple {
            self.trunk()
        } else {
            self.single_root()
        };
        let base = rows[0][0];
        self.crown_rows(&mut rows);
        Profiles {
            trunk: sample(&rows, levels),
            roots: if multiple {
                self.branches(levels)
            } else {
                Vec::new()
            },
            collar: self.collar(levels),
            base,
        }
    }

    fn single_root(&self) -> Vec<Row> {
        let [u, v, h] = self.apices[0].to_array();
        let q = &self.noise;
        let stations: [[f64; 2]; 10] = [
            [1., 0.010],
            [0.997, 0.089],
            [0.987, 0.189],
            [0.966, 0.266],
            [0.892, 0.390],
            [0.734, 0.572],
            [0.464, 0.767],
            [0.243, 0.887],
            [0.088, 0.956],
            [0., 1.],
        ];
        stations
            .into_iter()
            .map(|[t, r]| {
                let k = t * (1. - t);
                let cx = u * (0.31 * t + 0.69 * t.powi(4)) + (1.19 * q[2] - 0.68) * k;
                let cy = v * (0.74 * t + 0.26 * t * t) + (1.66 * q[1] - 0.28) * k;
                let rx = self.a * r * (1. - 0.008 * t + 0.026 * q[14] * (PI * t * 1.52).sin());
                let ry = self.b
                    * r
                    * (1. + if self.class == 3 { 0.072 } else { 0.02 } * t - 0.32 * t.powi(10));
                [t * h, rx, cy - ry, cy + ry, cx]
            })
            .collect()
    }

    fn trunk(&self) -> Vec<Row> {
        let a = self.a;
        let b = self.b;
        let split = match (self.upper, self.class) {
            (true, 4) => 6.22,
            (true, 6) => 3.54,
            (true, 7) => 4.33,
            (true, 8) => {
                if self.side > 0. {
                    7.34
                } else {
                    8.15
                }
            }
            (false, 6) => 3.49,
            (false, 7) => 4.41,
            (false, 8) => {
                if self.side > 0. {
                    5.64
                } else {
                    6.72
                }
            }
            _ => unreachable!(),
        } + self.noise[7] * 0.23;
        let f: f64 = match self.class {
            8 => 0.81,
            7 => 0.955,
            _ => 1.,
        };
        let g = f.powf(0.4);
        vec![
            [-split - 0.34, 0.055, -0.085, 0.085, 0.],
            [-split - 0.18, a * 0.36 * f, -b * 0.39 * f, b * 0.39 * f, 0.],
            [-split + 0.05, a * 0.66 * f, -b * 0.69 * f, b * 0.69 * f, 0.],
            [
                -split + 0.72,
                a * 0.853 * f,
                -b * 0.870 * f,
                b * 0.870 * f,
                0.,
            ],
            [
                -split * 0.50,
                a * 0.959 * g,
                -b * 0.967 * g,
                b * 0.967 * g,
                0.,
            ],
            [-0.44, a * 0.988, -b * 0.991, b * 0.991, 0.],
            [0., a, -b, b, 0.],
        ]
    }

    fn branches(&self, levels: &[f32]) -> Vec<Vec<Section>> {
        let foot: &[[f64; 4]] = if self.upper && self.class == 4 {
            &[[0.01, -1.80, 2.10, 1.80], [0.01, 1.84, 1.97, 1.80]]
        } else if self.upper {
            let f = [1., 0.93, 0.87][self.class - 6];
            &[
                [-1.81 * f, -2.21 * f, 1.98 * f, 2.57 * f],
                [1.89 * f, -1.90 * f, 1.76 * f, 2.15 * f],
                [0.05, 2.10 * f, 2.74 * f, 2.44 * f],
            ]
        } else {
            let f = [1., 0.949, 0.92][self.class - 6];
            &[
                [-2.06 * f, 0.02, 2.11 * f, 4.05 * f],
                [2.04 * f, -0.02, 2.03 * f, 3.82 * f],
            ]
        };
        let stations: [[f64; 2]; 12] = [
            [1., 0.016],
            [0.996, 0.130],
            [0.980, 0.265],
            [0.941, 0.354],
            [0.803, 0.575],
            [0.645, 0.731],
            [0.405, 0.907],
            [0.300, 0.977],
            [0.226, 0.986],
            [0.125, 0.862],
            [0.056, 0.36],
            [0.016, 0.02],
        ];
        foot.iter()
            .enumerate()
            .map(|(j, &[x, y, rx, ry])| {
                let [u, v, tip] = self.apices[j].to_array();
                let bow = if !self.upper && j == 0 {
                    -0.86
                } else if self.upper && j == 0 && self.class >= 6 {
                    -0.49
                } else {
                    0.30
                };
                let flare = if self.upper {
                    if j == 2 { 0.67 } else { -0.29 }
                } else {
                    0.11
                };
                let rows = stations.map(|[t, r]| {
                    let k = 4. * t * (1. - t);
                    let progress = 0.47 * t + 0.53 * t * t;
                    let factor = cubic((t - 0.082) / 0.457);
                    let cx = x + (u - x) * progress + (bow + 0.29 * self.noise[8 + j]) * k * factor;
                    let cy =
                        y + (v - y) * progress + (flare + 0.21 * self.noise[11 + j]) * k * factor;
                    let a = rx * r;
                    let b = ry * r * (1. - if self.upper { 0.13 } else { 0.31 } * t.powi(6));
                    [tip * t, a, cy - b, cy + b, cx]
                });
                sample(&rows, levels)
            })
            .collect()
    }

    fn crown_rows(&self, rows: &mut Vec<Row>) {
        // Fractions of height, width, facial depth and lingual depth.
        #[rustfmt::skip]
        let control:[[f64;4];8]=match self.class {
            3=>[[0.08,0.739,-0.948,0.924],[0.21,0.814,-0.978,0.943],[0.38,0.910,-0.977,0.78],
                [0.55,0.986,-0.941,0.530],[0.69,1.016,-0.895,0.312],
                [0.82,0.949,-0.824,0.139],[0.93,0.787,-0.735,-0.011],[1.05,0.61,-0.59,-0.112]],
            1|2 if self.upper=>[[0.09,0.775,-0.936,0.925],[0.19,0.807,-0.959,0.914],[0.30,0.845,-0.981,0.745],
                [0.44,0.896,-0.986,0.412],[0.59,0.972,-0.969,0.144],[0.77,1.016,-0.919,-0.064],
                [0.89,1.023,-0.854,-0.199],[1.05,0.889,-0.739,-0.303]],
            1|2=>[[0.10,0.706,-0.953,0.881],[0.22,0.771,-0.993,0.806],[0.34,0.831,-0.963,0.659],
                [0.46,0.897,-0.875,0.54],[0.62,0.965,-0.738,0.407],[0.80,1.013,-0.562,0.265],
                [0.925,1.012,-0.469,0.187],[1.05,0.951,-0.393,0.108]],
            4|5=>[[0.087,0.803,0.939,0.916],[0.19,0.873,0.986,0.972],[0.37,0.954,0.995,1.012],
                [0.54,0.998,0.961,1.009],[0.67,1.009,0.923,0.971],[0.77,0.989,0.874,0.924],
                [0.89,0.918,0.776,0.835],[1.05,0.85,0.690,0.725]],
            _=>[[0.09,0.833,0.935,0.916],[0.21,0.91,0.995,0.971],[0.37,0.972,1.,1.012],
                [0.54,1.006,0.976,1.002],[0.657,1.011,0.958,0.984],[0.767,0.991,0.923,0.949],
                [0.88,0.963,0.867,0.895],[1.06,0.916,0.780,0.828]],
        };
        let w = self.width * 0.5;
        let d = self.depth * 0.5;
        for [t, mut k, mut front, mut back] in control {
            let h = t * self.tip.z;
            if self.class <= 3 {
                if self.class == 3 && !self.upper {
                    front += 0.18 * t * t;
                    back += 0.19 * t;
                }
                if self.class == 2 {
                    k = k - 0.075 * t.powi(6) - 0.013 * (1. - t);
                }
                let shift = if self.class < 3 {
                    (0.04 + self.noise[4] * 0.093) * t + (self.tip.y / 2. + 0.27) * t.powi(4) * 0.22
                } else {
                    -0.08 * t + 0.07 * self.noise[4] * t
                };
                rows.push([h, w * k + 0.176 * t.powf(0.9), d * front, d * back, shift]);
            } else {
                let tilt = if self.upper {
                    -0.26
                } else {
                    match self.class {
                        4 => 1.16,
                        5 => 0.68,
                        _ => 0.41,
                    }
                };
                let shift = tilt * t.powf(1.4);
                rows.push([
                    h,
                    w * k + 0.095 * t.sqrt(),
                    -d * front + shift,
                    d * back + shift,
                    (0.026 + self.noise[4] * 0.092) * t,
                ]);
            }
        }
    }

    fn collar(&self, levels: &[f32]) -> Vec<f32> {
        let values = match self.class {
            1 | 2 => [0.052, 0.149, 0.239, 0.303, 0.407, 0.474, 0.35, 0.192, 0.057],
            3 if self.upper => [0.033, 0.093, 0.162, 0.213, 0.227, 0.187, 0.108, 0.038, 0.],
            3 => [
                0.042, 0.118, 0.227, 0.292, 0.334, 0.282, 0.166, 0.082, 0.012,
            ],
            4 | 5 => [0.084, 0.164, 0.241, 0.211, 0.109, 0.062, 0.025, 0.003, 0.],
            _ if self.upper => [0.139, 0.268, 0.462, 0.389, 0.169, 0.067, 0.022, 0., 0.],
            _ => [0.116, 0.222, 0.392, 0.311, 0.144, 0.061, 0.017, 0., 0.],
        };
        let mut rows = vec![(-3.74, DVec4::ZERO)];
        rows.extend(
            values
                .into_iter()
                .enumerate()
                .map(|(i, v)| (i as f64 - 2., DVec4::splat(v))),
        );
        rows.push((7.2, DVec4::ZERO));
        levels
            .iter()
            .map(|&z| profile(&rows, z as f64).x as f32)
            .collect()
    }
}
