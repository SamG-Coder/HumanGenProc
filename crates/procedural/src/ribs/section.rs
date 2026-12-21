//! Warp straight loft radii onto the curved shaft. Axial offsets are applied
//! along the local tangent, including the irregular surfaces of the end caps.

use super::{SEGMENTS, arc::Arc, gaussian as g};
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

pub(super) struct Sweep<'a> {
    pub number: usize,
    pub arc: &'a Arc,
    pub radii: &'a [DVec2],
}

impl Sweep<'_> {
    fn tilt(&self, u: f64, d: f64) -> f64 {
        let i = self.number as f64;
        let base = 0.115
            + 0.28 * (2. * PI * u - 0.65).sin()
            + 0.18 * (3. * PI * u + 0.44 * i).sin() * g(u, 0.58, 0.28);
        match self.number {
            1 => base + 1.22 * (1. - g(d, 0., 21.)),
            2 => base + 0.47 * g(u, 0.38, 0.24),
            11 | 12 => 0.2 * (u * PI * 1.74).sin(),
            _ => {
                base + 0.37 * g(u, 0.72, 0.23) - 0.30 * g(u, 0.31, 0.16)
                    + 0.135 * (i * 0.89 + u * 9.).sin() * g(u, 0.56, 0.31)
            }
        }
    }

    pub fn ring(&self, j: usize, scale: f64, cap: f64, vertices: &mut Vec<DVec3>) {
        let number = self.number;
        let i = number as f64;
        let fixed = number <= 10;
        let points = &self.arc.points;
        let last = points.len() - 1;
        let d = self.arc.distances[j];
        let u = d / self.arc.distances[last];
        let tangent = (points[(j + 1).min(last)] - points[j.saturating_sub(1)]).normalize();
        let horizontal = DVec3::Z.cross(tangent).normalize();
        let vertical = tangent.cross(horizontal).normalize();
        let (sin_t, cos_t) = self.tilt(u, d).sin_cos();
        let ha = horizontal * cos_t + vertical * sin_t;
        let va = vertical * cos_t - horizontal * sin_t;
        let neck = self.arc.neck;
        let crest = g(d, 10., 6.);
        let knob = g(d, neck + 0.95, 3.58);
        let ht = self.radii[j].y
            * (1. + 0.064 * g(u, 0.84, 0.10) - 0.11 * g(u, 0.41, 0.08) + 0.04 * g(u, 0.26, 0.062));
        let thick = self.radii[j].x * (1. - 0.10 * g(u, 0.52, 0.21));
        let along = g(u, 0.52, 0.4) * (1. - g(d, 0., 20.));
        let sulcus = match number {
            3..=10 => g(u, 0.40, 0.27),
            2 => 0.68 * g(u, 0.29, 0.13),
            11 => 0.52 * g(u, 0.33, 0.16),
            _ => 0.,
        };
        let shaft = 1. - g(d, 0., 31.);
        for k in 0..SEGMENTS {
            let th = 2. * PI * k as f64 / SEGMENTS as f64;
            let (v, h) = th.sin_cos();
            let inside = (-h).max(0.);
            let outside = h.max(0.);
            let top = v.max(0.);
            let angle = g(d + v * 2.4, self.arc.bend + 3., 3.1);
            let mut x = h * thick * (1. + 0.34 * v * along);
            let mut b = v * ht;

            // Inferior lip and costal groove on the inner face.
            x += along * (0.58 * v - 0.62 * v * v + 0.23 * (d * 0.084 + 0.71 * i + v * 0.5).sin());
            x += inside * sulcus * (1.58 * g(v, -0.59, 0.21) - 0.72 * g(v, -0.83, 0.12));
            x -= 0.55 * along * inside * g(v, 0.49, 0.21);
            b += along
                * (0.34 * (d * 0.14 + 0.61 * i + v).sin()
                    + 0.2 * (d * 0.24 + 0.29 * i - v).cos() * v);
            if fixed {
                // The superior crest and the two faces of the tubercle.
                b += crest * top.powi(5) * 0.85 + 0.96 * knob * top.powi(2);
                x += knob * (2.74 * outside.powi(2)) - 0.65 * inside * knob;
                x += outside * g(d, neck + 4.71, 2.2) * g(v, 0.45, 0.43) * 1.1;
                x -= outside * g(d, neck + 1.41, 1.43) * g(v, -0.22, 0.38) * 0.54;
                x += 0.93 * outside.powi(2) * angle;
            }
            match number {
                1 => {
                    x += outside
                        * (1.04 * g(u, 0.69, 0.034)
                            - 1.24 * g(u, 0.614, 0.032)
                            - 1.02 * g(u, 0.769, 0.04));
                    b += 2.16 * top * g(u, 0.697, 0.029);
                }
                2 => x += outside * g(u, 0.51, 0.067) * (1.77 + 0.52 * (50. * u + v).sin()),
                3..=9 => x += 0.77 * outside * g(u + v * 0.013, 0.59 + 0.008 * i, 0.033),
                _ => {}
            }
            if fixed {
                x += 0.36 * h * g(u, 0.985, 0.026) * (4. * th + i).sin();
                b += 0.38 * g(u, 0.99, 0.027) * (3. * th + i * 0.44).sin();
                if number >= 2 {
                    x += outside
                        * shaft
                        * (0.27 * g(v, -0.13 + 0.14 * (6. * u).sin(), 0.31)
                            - 0.31 * g(v, -0.59, 0.29));
                    x += shaft * 0.52 * g(u, 0.82, 0.12) * v;
                    b -= shaft * 0.54 * g(v, -0.93, 0.18) * g(u, 0.49, 0.27);
                    x += shaft * 0.42 * g(u, 0.85, 0.1) * outside * g(v, 0.62, 0.13);
                    x += 0.84 * angle * outside * g(v, 0.25, 0.45);
                }
                x += 0.43 * knob * outside * g(v, -0.38, 0.27);
                b += g(d, neck + 2.91, 2.47) * top.powi(2) * 1.24;
                b += crest * top.powi(4) * (0.24 + 0.18 * (1.62 * d + i).sin());
                x -= g(d, neck - 0.85, 2.23) * 0.33 * inside;
            } else {
                x += 0.35 * along * h * (2.2 * PI * u + v).sin();
                b += 0.45 * along * v * (5. * PI * u + v).sin();
            }

            // Directional relief at attachments, and shallow shaft striations.
            let relief = 0.088 * (7. * th + i + 0.18 * d).sin() * (0.62 * d - i).cos()
                + 0.058 * (10. * th - 0.18 * d + i).cos();
            let mask = g(d, neck + 3., 10.) + angle + 0.97 * g(u, 0.975, 0.041);
            x += relief * mask * h;
            b += relief * mask * v;
            let stria = 0.092 * (th * 9. + 4.7 * u + (d * 0.15).sin() * 0.45).sin()
                + 0.063 * (th * 6. + i * 0.54 + d * 0.044).cos();
            x += shaft * (outside + 0.43 * inside) * stria;
            b += shaft
                * v
                * (0.11 * (3. * th + 0.31 * d + 0.38 * i).sin()
                    + 0.089 * (4. * th + 0.2 * d).sin());
            if fixed {
                x -= 0.47 * g(u, 0.955, 0.055) * g(v, 0.33, 0.32) * outside;
                x += 0.43 * g(u, 0.965, 0.054) * g(v, -0.56, 0.25) * outside;
                b += 0.45 * g(u, 0.978, 0.038) * (2. * th + i).sin();
            }
            let mut axial = cap;
            if cap > 0. {
                if fixed {
                    axial -= 0.77 * (1. - scale);
                    axial += scale
                        * (0.41 * (th * 3. + i * 0.57).sin() + 1.12 * v - 0.64 * h
                            + 0.24 * (6. * th + i * 0.4).sin()
                            + 0.14 * (8. * th + i).cos());
                } else {
                    axial += scale * 0.37 * v;
                }
            } else if cap < 0. && (2..=9).contains(&number) {
                axial -= g(v * scale + 0.09 * h * scale, -0.015, 0.15) * 0.51 * (1. - 0.23 * h);
            }
            let mut p = points[j] + scale * (x * ha + b * va) + tangent * axial;

            // Seat upper facets at the intervertebral disc.
            if (2..=9).contains(&number) {
                let falloff = g(d, 0., 10.);
                let up = ((p.z - self.arc.head_z + 5.) / 11.).clamp(0., 1.);
                let (rise, back) = if number == 2 {
                    (2.35, 1.9)
                } else {
                    (3.35, 1.5)
                };
                p.z += falloff * (rise + 1.4 * up);
                p.x -= falloff * (0.24 + back * up.powi(2));
                p.y += falloff * up * [-6., -6., -5., -4., -2., 0., 2., 4.][number - 2];
            }
            if (8..=10).contains(&number) {
                p.y += g(d, neck, 6.) * (i - 7.) * 0.88;
            }
            vertices.push(p);
        }
    }
}
