//! Crown envelopes and the worn occlusal surfaces of the two arches.
use super::{Tooth, cubic, cubic32, g, g32, smooth_max, smooth_min, superellipse, table::Table};
use std::f64::consts::PI;

impl Tooth {
    pub(super) fn anterior(&self, x: f32, y: f32, ry: f32, t: f64) -> f64 {
        let incisor = self.class < 3;
        let q = &self.noise;
        let b = f64::from(ry);
        let amount = cubic(t / 0.39);
        let strength = if self.upper { 1. } else { 0.61 };
        let twist = match self.class {
            2 => 0.36,
            1 if self.upper => 0.18,
            _ => 0.095,
        };
        let mut v =
            f64::from(y) - f64::from(twist * x.max(0.).powi(2) - 0.042 * x) * cubic(t / 0.92) / b;
        let u = f64::from(x)
            * (1.
                + if incisor { 0.202 } else { 0.216 }
                    * cubic((v + 0.15) / 1.1)
                    * cubic(t / 0.189)
                    * (0.27 + 0.73 * g((t - 0.38) / 0.42)));
        let power = 2.04
            + match self.class {
                1 => 0.856,
                2 => 0.664,
                _ => 0.51,
            } * amount
            + if incisor { 0.848 } else { 0.461 } * cubic((t - 0.70) / 0.272);

        // Facial lobe, cingulum, marginal ridges and lingual fossa.
        let (central, spread) = if incisor {
            (0.122, 0.316)
        } else {
            (0.327, 0.366)
        };
        let mut front = (central * g((u + 0.045) / spread)
            - 0.128 * g((u - 0.406 + 0.083 * t - 0.02 * q[10]) / 0.105)
            - 0.103 * g((u + 0.467 - 0.097 * t + 0.032 * q[11]) / 0.128))
            * g((t - 0.58) / 0.372);
        if !self.upper {
            front *= 0.865;
        }
        let groove = if (self.upper && self.class == 1) || (!self.upper && self.class == 2) {
            0.17
        } else {
            0.006
        };
        let mut back = (0.349 * g((u - groove) / 0.388) * g((t - 0.212) / 0.112)
            + 0.697 * g((u.abs() - (0.432 + 0.389 * t)) / 0.158) * g((t - 0.516) / 0.338)
            - 0.294 * g(u / 0.56) * g((t - 0.498) / 0.227))
            * strength;
        if self.class == 2 && self.upper {
            back -= 0.20 * g((u - groove * 0.34) / 0.124) * g((t - 0.347) / 0.055);
        }
        if self.class == 3 {
            back += (0.749 * g((u + 0.061) / 0.259) - 0.212 * g((u.abs() - 0.37) / 0.135))
                * g((t - 0.50) / 0.32)
                * strength;
        }
        v += (front * cubic(-v / 0.71) - back * cubic(v / 0.75)) * cubic(t / 0.10) / b;
        v -= if incisor { 0.396 } else { 0.36 } * u * u * amount / b;
        superellipse(u, v, power)
    }

    pub(super) fn anterior_cap(&self, x: f64, y: f64) -> f64 {
        let u = x / (self.width * 0.5);
        let v = y - self.tip.y;
        let h = self.tip.z;
        let q = &self.noise;
        if self.class == 3 {
            let dx = x - self.tip.x;
            let cusp = h + 0.337
                - 0.548 * (dx * dx + 0.086).sqrt()
                - 0.218 * (v * v + 0.14).sqrt()
                - 0.092 * v * v
                - 0.047 * dx;
            let wear = h + 0.035 * v + 0.068 * dx + 0.020 * q[6];
            return smooth_min(cusp, wear, 0.163);
        }
        let distal = if self.class == 2 {
            1.073
        } else if self.upper {
            0.599
        } else {
            0.213
        };
        let slant = if self.class == 2 { 0.118 } else { 0.024 };
        h + if self.upper && self.class == 1 {
            0.103
        } else {
            0.
        } - 0.118 * u * u
            - 0.195 * u.powi(8)
            - (slant + q[0] * 0.096) * u
            - distal * u.max(0.).powi(6)
            - if self.upper { 0.089 } else { -0.109 } * v
            + 0.023 * (8.1 * u + q[2]).cos()
            + 0.016 * (13. * u + q[7]).sin()
            - 0.055 * v * v
    }

    pub(super) fn posterior(&self, x: f32, y: f32, rx: f32, ry: f32, t: f64) -> f64 {
        let i = self.class;
        let amount = cubic(t / 0.565);
        let p = 2.038
            + amount
                * match i {
                    4 => 0.645,
                    5 => 0.458,
                    _ if self.upper => 1.036,
                    _ => 1.166,
                };
        let mut u = f64::from(x);
        let mut v = f64::from(y);
        let b = f64::from(ry);
        if i < 6 {
            let slender = match i {
                4 if !self.upper => 0.21,
                4 => 0.128,
                _ => 0.075,
            };
            u *= 1. + f64::from(slender * cubic32(y + 0.06)) * cubic(t / 0.66);
            if self.upper && i == 4 {
                u -= 0.227
                    * cubic(-u / 0.91)
                    * f64::from(g32((y + 0.172) / 0.225))
                    * g((t - 0.08) / 0.327)
                    * cubic(t / 0.095)
                    / f64::from(rx);
            }
            let raised = 0.253 * g((u - 0.012) / 0.346) - 0.125 * g((u.abs() - 0.474) / 0.158);
            v += raised * g((t - 0.471) / 0.413) * f64::from(cubic32(-y / 0.53)) * cubic(t / 0.087)
                / b;
            if !self.upper && i == 5 {
                v += 0.208 * g((u - 0.116) / 0.092) * g((t - 0.824) / 0.22) * cubic(v / 0.71) / b;
            }
            return superellipse(u, v, p);
        }

        let end = match i {
            8 => 0.158,
            7 => 0.098,
            _ => 0.074,
        };
        let facial: &[(f64, f64)];
        let lingual;
        if self.upper {
            u -= f64::from(if i == 6 { 0.139 } else { 0.17 } * y) * cubic(t / 0.61);
            let reduction = match i {
                8 => 0.425,
                7 => 0.106,
                _ => 0.,
            };
            v *= 1.
                + end * amount * u
                + reduction * cubic(u + 0.21) * f64::from(cubic32(y + 0.15)) * amount;
            if i == 8 {
                u *= 1. + if self.side > 0. { 0.173 } else { 0.331 } * cubic(v) * amount;
            }
            facial = if i == 6 {
                &[(-0.145, 1.)]
            } else {
                &[(-0.115, 1.)]
            };
            lingual = match i {
                6 => 0.248,
                7 => 0.324,
                _ => 0.392,
            };
            if i == 6 {
                v -= 0.219 * g((u + 0.514) / 0.238) * g((t - 0.611) / 0.198) * cubic(v / 0.7) / b;
            }
        } else {
            v *= 1. + end * amount * u;
            if i == 6 || (i == 8 && self.side > 0.) {
                u -= 0.044 * g((v + 0.339) / 0.31) * f64::from(cubic32(x / 0.7)) * amount;
                facial = &[(-0.21, 1.), (0.415, 0.68)];
                lingual = -0.069;
            } else {
                facial = &[(0.002, 1.)];
                lingual = 0.007;
            }
        }
        for (j, &(location, depth)) in facial.iter().enumerate() {
            let mid = location
                + if j == 0 { -0.045 } else { 0.114 } * (t - 0.733)
                + 0.021 * self.noise[12 + j];
            let depression = (0.264 * g((u - mid) / 0.091) + 0.158 * g((u - mid) / 0.226)) * depth;
            v -= depression * g((t - 0.759) / 0.281) * cubic(-v / 0.72) / b;
        }
        let (lingual_groove, buccal_groove, bulge) =
            if !self.upper && i != 6 && !(i == 8 && self.side > 0.) {
                // Here u has not yet been promoted from the sampled section.
                (
                    f64::from(0.237 * g32((x - lingual as f32) / 0.109)),
                    f64::from(0.138 * g32((x + 0.413) / 0.286)),
                    f64::from(0.112 * g32((x + 0.517) / 0.245) + 0.086 * g32((x - 0.242) / 0.215)),
                )
            } else {
                (
                    if i == 8 && self.upper { 0.088 } else { 0.237 } * g((u - lingual) / 0.109),
                    0.138 * g((u + 0.413) / 0.286),
                    0.112 * g((u + 0.517) / 0.245) + 0.086 * g((u - 0.242) / 0.215),
                )
            };
        v += lingual_groove * g((t - 0.796) / 0.251) * cubic(v / 0.71) / b;
        v += buccal_groove * g((t - 0.285) / 0.138) * cubic(-v / 0.7) / b;
        v += bulge * g((t - 0.525) / 0.294) * cubic(-v / 0.684) / b;
        superellipse(u, v, p)
    }

    pub(super) fn posterior_cap(&self, x: f32, y: f32, table: &Table) -> f64 {
        let i = self.class;
        let (w, d) = (self.width * 0.5, self.depth * 0.5);
        let u = f64::from(x) / w;
        let v = f64::from(y) / d;
        let q = &self.noise;
        let a = u + 0.037 * q[14] * (v * 3.9).sin() + 0.019 * q[15] * (u * 6.1 + v * 2.9).cos();
        let b = v + 0.035 * q[16] * (u * 3.7).sin() + 0.021 * q[17] * (v * 6.3 + u * 3.2).cos();
        let wear = [0.287, 0.263, 0.371, 0.253, 0.157][i - 4] * (1. + 0.23 * q[13]);
        let mut z = -100.;
        for (j, &[u, v, drop, m, n]) in table.cusps.iter().enumerate() {
            let dx = (a - u) * w;
            let dy = (b - v) * d;
            let r = ((dx / m).powi(2) + (dy / n).powi(2) + 0.201).sqrt();
            let crown = 0.768 * (0.448 - r);
            let limit = 0.049 * q[18 + j] * dx + 0.079 * q[23 + j] * dy;
            let cone = smooth_min(crown + wear, limit, 0.181) - drop + 0.052 * q[28 + j];
            z = smooth_max(z, cone, 0.672);
        }

        // Project each sample onto a ridge or a piecewise linear fissure.
        let distance = |[u, v]: [f64; 2], [s, t]: [f64; 2]| {
            let (dx, dy) = ((s - u) * w, (t - v) * d);
            let (x, y) = ((a - u) * w, (b - v) * d);
            let f = ((x * dx + y * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
            (((x - f * dx).powi(2) + (y - f * dy).powi(2)).sqrt(), f)
        };
        for &(start, end, mag, width) in &table.ridges {
            let (r, t) = distance(start, end);
            z += mag * 1.12 * g(r / (width * 1.071)) * (t * PI).sin().powf(1.47);
        }
        for sign in [-1., 1.] {
            let height = -0.627 - if sign == 1. { 0.093 } else { 0. };
            let ycenter = if i == 4 && !self.upper { 0.176 } else { 0.061 };
            let dy = (b - ycenter) * d;
            let dx = (a
                - sign * (if i <= 5 { 0.768 } else { 0.813 } - 0.053 * dy.powi(2) / 4.)
                - if i >= 6 && self.upper { 0.09 * b } else { 0. })
                * w;
            let mut ridge = height - 0.634 * ((dx * dx + 0.113).sqrt() - 0.337) - 0.021 * dy * dy;
            if i == 4 && !self.upper {
                ridge -= 0.321 + 0.316 * dy;
            }
            ridge -= 0.617 * (dy.abs() - 1.33).max(0.).powi(2);
            z = smooth_max(z, ridge, 0.392);
        }

        let mut cut = 0f64;
        for &(mag, path) in &table.valleys {
            let r = path
                .windows(2)
                .map(|s| distance(s[0], s[1]).0)
                .fold(999., f64::min);
            let shape = 0.614 * g(r / 0.153) + 0.386 * g(r / 0.373);
            cut = cut.max(mag * shape * 1.247);
        }
        z -= cut;
        for &[u, v] in &table.pits {
            let oval = |size: f64| g((a - u) / (size / w)) * g((b - v) / (size / d));
            z -= 0.174 * oval(0.212);
            z -= 0.068 * oval(0.391);
        }
        let fossa = g(a / 0.787) * g(b / 0.683);
        z += fossa
            * (0.056 * (f64::from(3.233 * x) + q[5]).sin() * (f64::from(2.887 * y) + q[1]).sin()
                + 0.043
                    * (f64::from(4.961 * x + 0.946 * y) + q[26]).sin()
                    * (f64::from(1.912 * y) + q[17]).cos());
        let bend = match i {
            4 | 5 => 0.024,
            6 => 0.082,
            _ => 0.103,
        };
        z += f64::from(self.crown as f32 * bend * x);
        self.tip.z + z
    }
}
