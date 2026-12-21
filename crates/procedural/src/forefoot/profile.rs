//! Longitudinal sections. Each knot specifies a fraction of the bone
//! length and three weights for the base, shaft and head radii.
use super::{Bone, Kind::*, g};
use glam::{DVec3, Vec3};
use std::f64::consts::{PI, TAU};

type Band = [f64; 4];
const MET: &[Band] = &[
    [0., 0.84, 0., 0.],
    [0.028, 0.98, 0., 0.],
    [0.071, 1., 0., 0.],
    [0.115, 0.98, 0., 0.],
    [0.156, 0.86, 0.1, 0.],
    [0.197, 0.56, 0.39, 0.],
    [0.24, 0.2, 0.8, 0.],
    [0.3, 0.07, 0.93, 0.],
    [0.38, 0., 1., 0.],
    [0.51, 0., 0.97, 0.],
    [0.62, 0., 1., 0.],
    [0.7, 0., 1.05, 0.],
    [0.755, 0., 0.84, 0.21],
    [0.79, 0., 0.52, 0.49],
    [0.82, 0., 0.15, 0.86],
    [0.852, 0., 0., 0.99],
    [0.89, 0., 0., 1.],
    [0.925, 0., 0., 0.965],
    [0.956, 0., 0., 0.83],
    [0.98, 0., 0., 0.6],
    [0.995, 0., 0., 0.3],
];
const TOE: &[Band] = &[
    [0., 0.82, 0., 0.],
    [0.043, 0.97, 0., 0.],
    [0.115, 1., 0., 0.],
    [0.174, 0.91, 0.08, 0.],
    [0.245, 0.42, 0.55, 0.],
    [0.34, 0.12, 0.85, 0.],
    [0.44, 0., 1., 0.],
    [0.55, 0., 0.97, 0.],
    [0.64, 0., 0.92, 0.1],
    [0.715, 0., 0.6, 0.38],
    [0.78, 0., 0.14, 0.87],
    [0.83, 0., 0., 1.],
    [0.9, 0., 0., 0.98],
    [0.953, 0., 0., 0.84],
    [0.987, 0., 0., 0.51],
];

fn signed_power(x: f64, k: f64) -> f64 {
    x.abs().powf(k).copysign(x)
}

impl Bone {
    fn bands(&self, left: bool) -> Vec<Band> {
        let met = self.kind == Metatarsal;
        let mut knots = if met { MET } else { TOE }.to_vec();
        // Extra sections maintain registration of the left M3 lesion.
        if self.lesion(left) {
            for n in 1..19 {
                let t = 0.51 + 0.11 * n as f64 / 19.;
                knots.push([t, 0., 0.97 + 0.03 * (t - 0.51) / 0.11, 0.]);
            }
            for n in 1..14 {
                let t = 0.62 + 0.08 * n as f64 / 14.;
                knots.push([t, 0., 1. + 0.05 * (t - 0.62) / 0.08, 0.]);
            }
            knots.sort_by(|a, b| a[0].total_cmp(&b[0]));
        }
        // Piecewise monotone Hermite interpolation with unweighted harmonic tangents.
        let slopes: Vec<[f64; 3]> = knots
            .windows(2)
            .map(|p| std::array::from_fn(|i| (p[1][i + 1] - p[0][i + 1]) / (p[1][0] - p[0][0])))
            .collect();
        let mut deriv = vec![slopes[0]];
        for p in slopes.windows(2) {
            deriv.push(std::array::from_fn(|i| {
                let (a, b) = (p[0][i], p[1][i]);
                if a * b > 0. { 2. * a * b / (a + b) } else { 0. }
            }));
        }
        deriv.push(*slopes.last().unwrap());
        let samples = if met {
            85.
        } else if self.ray == 1 {
            57.
        } else {
            43.
        };
        let mut out = Vec::new();
        for (k, p) in knots.windows(2).enumerate() {
            let dt = p[1][0] - p[0][0];
            let n = (dt * samples).round_ties_even().max(1.) as usize;
            for j in 0..n {
                let w = j as f64 / n as f64;
                let m = w * w * (3. - 2. * w);
                let mut row = [0.; 4];
                row[0] = p[0][0] + w * dt;
                for i in 0..3 {
                    row[i + 1] = (1. - m) * p[0][i + 1]
                        + m * p[1][i + 1]
                        + dt * w * (1. - w) * ((1. - w) * deriv[k][i] - w * deriv[k + 1][i]);
                }
                out.push(row);
            }
        }
        out.push(*knots.last().unwrap());
        out.push([1., 0., 0., 0.12]);
        out
    }

    pub(super) fn sections(&self, n: usize, left: bool) -> Vec<Vec3> {
        let bands = self.bands(left);
        // The exponent-two bl_shape.loft grid starts at the plantar pole.
        let angles: Vec<_> = (0..n)
            .map(|j| {
                let angle = j as f64 * TAU / n as f64;
                (-angle.cos()).atan2(angle.sin()).rem_euclid(TAU)
            })
            .collect();
        let mut points = Vec::with_capacity((bands.len() + 4) * n + 2);
        let mut ring = |band, r| {
            for &u in &angles {
                points.push(self.position(band, u, r, left));
            }
        };
        for r in [0.12, 0.37, 0.69, 0.90] {
            ring(bands[0], r)
        }
        for band in bands {
            ring(band, 1.)
        }
        for start in [0, points.len() - n] {
            let sum: DVec3 = points[start..start + n].iter().sum();
            points.push(sum / n as f64);
        }
        points.into_iter().map(|p| p.as_vec3()).collect()
    }

    fn position(&self, [t, b, a, h]: Band, u: f64, r: f64, left: bool) -> DVec3 {
        let i = self.ray as f64;
        let met = self.kind == Metatarsal;
        let tip = self.kind == Distal;
        let radius = |k: usize| (self.base[k] * b + self.shaft[k] * a + self.head[k] * h) * r;
        let (q, c) = u.sin_cos();
        let k = 1. - 0.26 * b - 0.10 * h;
        let mut x = radius(0) * signed_power(c, k);
        let mut z = radius(1) * signed_power(q, k);
        let mut y = 0.;
        let lateral = c.max(0.);
        let medial = (-c).max(0.);
        let plantar = (-q).max(0.);
        let dorsal = q.max(0.);
        let arch = (PI * t).sin();
        if met {
            // Wedge bases, dorsal crests, interosseous impressions and arch.
            x *= 1.
                + if (2..=4).contains(&self.ray) {
                    0.21
                } else {
                    0.055
                } * q
                    * b;
            x += a * r * (0.44 * (2. * u + i * 0.4).sin() - 0.43 * g(q + 0.31, 0.24) * c);
            z += a * r * (0.45 * (3. * u + 0.33 * i).cos() + 0.30 * g(c, 0.24) * q);
            z += arch.powf(1.4) * [0., 2.1, 3.3, 3., 2.7, 1.8][self.ray];
            x += arch.powi(2) * [0., -1.7, -0.65, 0.9, 1.4, 2.1][self.ray];
            if self.ray >= 4 {
                y += x * 0.35 * g(t, 0.18)
            }
            match self.ray {
                4 => {
                    let flare = medial.powi(2) * r * g(t - 0.03, 0.10);
                    x -= 1.03 * flare;
                    y += 1.62 * flare;
                }
                5 => {
                    let bump = g(c - 1., 0.32) * g(q + 0.20, 0.61) * r * g(t - 0.072, 0.085);
                    x += 4.5 * bump;
                    y += 7. * bump;
                    z -= 1.4 * bump;
                }
                1 => {
                    z -= 2.1 * g(t - 0.12, 0.074) * g(c - 0.34, 0.42) * plantar * r;
                    x -= 1.45 * g(t - 0.865, 0.05) * medial.powi(5) * r;
                }
                _ => {}
            }
            // Plantar rails, central keel and dorsal sulcus.
            z += g(t - 0.888, 0.09)
                * r
                * if self.ray == 1 { 1.85 } else { 0.67 }
                * (g(c.abs() - 0.48, 0.24) - 0.6 * g(c, 0.21))
                * plantar;
            z -= g(t - 0.78, 0.039) * dorsal.powi(4) * r * 0.84;
            x -= g(t - 0.858, 0.028) * c.powi(5) * r * 0.91;
            y += z * 0.18 * h;
            if self.ray == 4 && left {
                z -= 0.26 * g(t - 0.57, 0.18) * plantar.powi(4)
            }
            // Oblique midshaft and intermetatarsal facet margins.
            let phase = u + (t - 0.42) * (0.73 - 0.23 * i);
            let ang = if self.ray > 1 { 0.34 } else { 0.24 } * (3. * phase - 0.66).sin();
            let anglef =
                ang + 0.17 * (5. * phase + 0.17 * i).cos() - 0.41 * g(q + 0.13, 0.26) * c * c;
            x += r * a * (anglef * c - 0.16 * c);
            z += r * a * (anglef * q + 0.35 * g(c - 0.19, 0.17) * dorsal);
            let m = g(t - 0.105, 0.050) * r;
            x += (0.29 + 0.11 * (3. * u + i).cos()) * m * c.powi(3);
            x -= 0.32 * g(t - 0.156, 0.026) * r * c.powi(3);
            z += r * dorsal * (0.52 * g(t - 0.057, 0.029) - 0.32 * g(t - 0.105, 0.026));
            if self.ray == 1 {
                x -= 0.92 * g(t - 0.108, 0.061) * medial.powi(4);
                z -= g(t - 0.148, 0.065) * g(c - 0.35, 0.28) * plantar;
            }
            if self.ray == 5 {
                x += 0.88 * g(t - 0.098, 0.062) * lateral.powi(3);
                z += 0.71 * g(t - 0.143, 0.044) * g(c - 0.48, 0.35) * dorsal;
            }
            // Distal collateral fossae, plantar flare and nutrient depression.
            x +=
                g(t - 0.884, 0.064) * c * (1.22 * plantar.powf(0.8) - 0.60 * dorsal + 0.41 * c * c);
            x -= 1.13 * g(t - 0.855, 0.035) * g(q - 0.13, 0.30) * c.powi(5);
            z -= 0.74 * g(t - 0.825, 0.034) * dorsal.powi(4);
            z += 0.32 * g(t - 0.879, 0.044) * dorsal;
            if self.ray == 1 {
                z += g(t - 0.90, 0.063)
                    * plantar
                    * (0.85 * g(c.abs() - 0.5, 0.15) - 0.78 * g(c, 0.13));
            } else {
                z -= g(t - 0.882, 0.064)
                    * plantar
                    * (0.98 * g(c.abs() - 0.54, 0.21) - 0.45 * g(c, 0.25));
            }
            x += 0.39 * g(t - (0.40 + 0.015 * i), 0.021) * g(q - 0.02 - 0.12 * c, 0.17) * medial;
        } else {
            z += arch.powi(2) * if self.kind == Proximal { 1.35 } else { 0.40 };
            x += 0.27 * (2. * u + 0.4 * i).sin() * a * r;
            z += 0.29 * plantar.powi(2) * (3. * u).cos() * a * r;
            if tip {
                z -= 0.56 * h * r * plantar;
                x += h * r * (0.27 * (6. * u + i).cos() + 0.14 * (11. * u).sin()) * c;
                y += h * 0.22 * r * (7. * u).cos();
            } else {
                x -= 0.49 * g(t - 0.81, 0.055) * c.powi(5);
                z -= 0.6 * g(c, 0.24) * q * h * r;
                y += g(x, self.head[0] * 0.30) * h * 0.76 * g(t - 1., 0.084);
            }
            let scale = if self.ray == 1 {
                1.34
            } else if self.kind == Middle {
                0.72
            } else {
                0.89
            };
            x += r * scale * c * (0.43 * g(t - 0.082, 0.045) - 0.28 * g(t - 0.175, 0.04));
            z += r * scale * q * (0.52 * g(t - 0.068, 0.053) - 0.29 * g(t - 0.176, 0.035));
            z -= r * scale * 0.63 * g(t - 0.19, 0.072) * g(c - 0.24, 0.44) * plantar;
            x += r * scale * a * c * (0.44 * g(q + 0.58, 0.22) - 0.35 * g(q, 0.28));
            z += r * scale * a * q * (0.18 * (3. * u + i).cos() + 0.18 * dorsal - 0.31 * plantar);
            if tip {
                // Ungual process and scalloped tuft.
                x *= 1. - 0.08 * g(t - 0.59, 0.143) + 0.01 * g(t - 0.86, 0.097);
                z += scale
                    * (-0.52 * g(t - 0.71, 0.13) * dorsal + 0.32 * g(t - 0.83, 0.09) * plantar);
                x += scale * c.powi(5) * (0.35 * g(t - 0.82, 0.07) - 0.16 * g(t - 0.67, 0.045));
                y += scale * 0.31 * g(t - 0.81, 0.11) * c.powi(4);
                z += scale * 0.27 * h * r * (4. * u + 0.19 * i).sin();
                z -= scale * 0.27 * h * g(t - 0.84, 0.10) * g(c, 0.51) * dorsal;
            } else {
                x += scale
                    * c.powi(3)
                    * (0.43 * g(t - 0.74, 0.042) - 0.6 * g(t - 0.84, 0.039) * g(q - 0.18, 0.42));
                z += scale * q * 0.4 * g(t - 0.894, 0.08) * g(c.abs() - 0.54, 0.19);
                y += scale * 0.35 * h * g(t - 0.989, 0.09) * g(x, self.head[0] * 0.36);
            }
        }
        let f = g(t - 0.47, 0.315) * r * if met { 1. } else { 0.67 };
        let ridges = 0.094 * (14. * u + t * 4. + i).sin()
            + 0.058 * (22. * u - t * 6.).cos()
            + 0.042 * (31. * u + 3. * t + i).sin();
        x += f * c * ridges;
        z += f * q * ridges;
        if r < 1. {
            y -= if met {
                0.60
            } else {
                (self.start.distance(self.end) * 0.078).min(1.65)
            } * (1. - r * r);
            if matches!(self.kind, Middle | Distal) {
                y += 0.64 * g(x, self.base[0] * 0.26) * (1. - r * r)
            }
        }
        self.start + (self.end - self.start) * t + DVec3::new(x, y, z)
    }
}
