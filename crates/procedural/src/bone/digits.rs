//! PSN511/model/hands.py, ray sections and pose. The thumb has no
//! intermediate phalanx. Radius and length are in millimetres.
use super::{Mesh, Surface, g};
use glam::DVec3;
use std::f64::consts::PI;
pub(super) const SEG: usize = 48;
const SHAFT: &[(f64, f64)] = &[
    (0., 0.07),
    (0.009, 0.51),
    (0.023, 0.83),
    (0.042, 0.97),
    (0.069, 1.),
    (0.10, 0.97),
    (0.145, 0.82),
    (0.2, 0.68),
    (0.29, 0.57),
    (0.39, 0.53),
    (0.51, 0.50),
    (0.65, 0.50),
    (0.74, 0.55),
    (0.8, 0.64),
    (0.85, 0.81),
    (0.91, 0.96),
    (0.94, 0.95),
    (0.97, 0.80),
    (0.99, 0.50),
    (0.998, 0.22),
    (1., 0.),
];
const TUFT: &[(f64, f64)] = &[
    (0., 0.05),
    (0.015, 0.51),
    (0.04, 0.91),
    (0.09, 1.),
    (0.14, 0.96),
    (0.21, 0.8),
    (0.31, 0.58),
    (0.46, 0.48),
    (0.58, 0.47),
    (0.69, 0.55),
    (0.76, 0.68),
    (0.82, 0.81),
    (0.86, 0.84),
    (0.91, 0.78),
    (0.96, 0.58),
    (0.992, 0.27),
    (1., 0.),
];

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Metacarpal,
    Proximal,
    Middle,
    Distal,
}
impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Metacarpal => "Metacarpal",
            Self::Proximal => "proximal hand phalanx",
            Self::Middle => "middle hand phalanx",
            Self::Distal => "distal hand phalanx",
        }
    }
}

struct Ray {
    digit: u8,
    kind: Kind,
    length: f64,
    radius: f64,
}
impl Ray {
    fn section(&self, t: f64, w: f64, a: f64) -> DVec3 {
        let Self {
            digit,
            kind,
            length: len,
            ..
        } = *self;
        let d = f64::from(digit);
        let met = kind == Kind::Metacarpal;
        let tuft = kind == Kind::Distal;
        let power = |x: f64| x.abs().powf(0.85).copysign(x);
        let (u, v) = (power(a.cos()), power(a.sin()));
        let mut bend = (PI * t).sin() * if met { 0.30 } else { 0.20 };
        let mut q = if t < 0.05 {
            t + 0.018 * g(t, 0.025) * (1. - w * w)
        } else {
            t
        };
        if !tuft && !met {
            q -= 0.032 * g(t - 1., 0.077) * g(u * w, 0.24);
        }
        let (mut width, mut height);
        if tuft {
            width = w * (1. + 0.045 * (7. * a).sin() * g(t - 0.84, 0.13));
            height = w * (0.84 - 0.36 * t);
            bend -= 0.22 * t;
        } else {
            width = w * (1. + 0.04 * (3. * a).sin() * g(t - 0.5, 0.3));
            height =
                w * if met { 1.08 } else { 0.85 } * (1. - 0.11 * g(t - 0.94, 0.08) * g(u, 0.22));
            if met {
                bend -= 0.23 * g(t - 0.90, 0.1);
            }
            if kind == Kind::Middle {
                let ridge = 0.13 * g(t - 0.54, 0.14) * g(v + 0.44, 0.30);
                width += ridge;
                height += ridge;
            }
        }
        let mut x = u * width;
        if met && digit != 1 {
            q -= if digit == 5 { 1.1 } else { 0.7 } * g(t, 0.1) / len;
            if digit == 2 || digit == 4 {
                let face = if digit == 2 { -u } else { u };
                q -= 3.35 * g(t - 0.035, 0.049) * face.max(0.).powi(2) / len;
            }
            if digit == 5 {
                q -= 1.35 * g(t, 0.07) / len;
            }
            if digit == 3 {
                x *= 1. - 0.096 * g(t - 0.06, 0.08);
            }
        }
        // Shaft twist, pits on the collateral surfaces, and raised borders.
        let shaft = (PI * t).sin().powi(2);
        let da = 0.10 * (d * 1.58 + kind as u8 as f64).sin() * shaft;
        let twist = shaft
            * if digit == 1 {
                0.34
            } else {
                0.18 * (d * 1.5).cos()
            };
        let volar = (-v).max(0.);
        let radial = u.max(0.);
        let angular = 0.07 * (3. * a + 0.32 * d).cos() * shaft
            + 0.034 * (5. * a + 1.1 * d).sin() * g(t - 0.19, 0.2);
        let bulge = 0.10 * g(t - 0.105, 0.041) * g(v + 0.4, 0.26);
        let pits = g(t - 0.927, 0.028) * g(v + 0.07, 0.27);
        x *= 1. + angular + bulge;
        let mut y = v * height * (1. + angular) + bend;
        y += 0.06 * shaft * volar * g(u, 0.35);
        y += 0.065 * g(t - 0.115, 0.071) * g(u, 0.25) * v.max(0.);
        if !tuft {
            x *= 1. - 0.205 * pits + 0.065 * g(t - 0.928, 0.051) * g(v + 0.04, 0.48);
            if met {
                y -= 0.095 * g(t - 0.895, 0.05) * volar;
                q -= 0.011 * g(t - 0.957, 0.047) * v.max(0.).powi(2);
                if digit == 3 {
                    q -= 0.026 * g(t - 0.043, 0.052) * v.max(0.) * radial;
                }
                if digit == 5 {
                    x -= 0.085 * g(t - 0.13, 0.06) * (-u).max(0.);
                }
            } else {
                x += 0.075 * u * g(t - 0.88, 0.062);
                y += 0.18 * g(t - 0.915, 0.092) * g(x, 0.25) * v * w;
                y -= 0.24 * g(t - 0.915, 0.092) * g(x, 0.21) * v * w;
                q -= 0.010 * g(t - 1., 0.071) * g(x, 0.24);
            }
        } else {
            y -= 0.15 * g(t - 0.22, 0.093) * g(u, 0.53) * volar;
            x *= 1. + 0.065 * g(t - 0.815, 0.083) * (11. * a + d).sin();
            y += 0.058 * (6. * a + 0.73 * d).sin() * g(t - 0.856, 0.092);
        }
        // Local relief around the two joint rims and attachment sites.
        let gate = g(t - 0.12, 0.08) + g(t - 0.82, 0.083);
        let rib = 0.053 * (8. * a + 0.63 * d + 2. * t).sin() * gate
            + 0.016 * (13. * a + 11. * t + d).sin() * shaft;
        x += rib * u;
        y += rib * v;
        y += 0.13 * volar * g(u, 0.38) * g(t - 0.15, 0.084);
        y += 0.095 * volar * g(u, 0.35) * g(t - 0.81, 0.055);
        y -= 0.047 * volar * (g(u - 0.55, 0.17) + g(u + 0.55, 0.17)) * shaft;
        if met {
            q -= 0.016 * g(t - 0.957, 0.061) * g(x, 0.32) * volar;
            y -= 0.145 * g(t - 0.9, 0.043) * volar * g(x.abs() - 0.54, 0.17);
            y += 0.109 * g(t - 0.932, 0.046) * volar * g(x, 0.23);
            x += 0.082 * u * g(t - 0.865, 0.033);
            y -= 0.115 * g(t - 0.26, 0.114) * g(u - 0.3, 0.21) * v.max(0.);
        } else if !tuft {
            y -= 0.14 * g(t - 0.93, 0.081) * g(x, 0.21) * v * w;
            y -= 0.11 * volar * g(t - 0.85, 0.054) * g(x.abs() - 0.45, 0.23);
            x *= 1. - 0.16 * g(t - 0.92, 0.028) * g(v, 0.22);
            if kind == Kind::Middle {
                y -= 0.132 * g(t - 0.46, 0.16) * volar * g(u.abs() - 0.75, 0.149);
                q += 0.021 * g(t, 0.05) * g(x.abs() - 0.35, 0.225) * w;
            }
        } else {
            y -= 0.135 * g(t - 0.865, 0.093) * volar * g(x.abs() - 0.45, 0.24);
            y += 0.042 * (15. * a + 0.89 * d).sin() * g(t - 0.875, 0.084) * volar;
            x += 0.08 * u * g(t - 0.854, 0.065);
        }
        let (s, c) = twist.sin_cos();
        DVec3::new(x * c - y * s + da, x * s + y * c, q)
    }
    fn build(&self, origin: DVec3, axis: DVec3) -> Mesh {
        let met = self.kind == Kind::Metacarpal;
        let tuft = self.kind == Kind::Distal;
        let right = axis.cross(DVec3::Y).normalize();
        let up = right.cross(axis);
        let pose = |p: DVec3| {
            origin
                + axis * (self.length * p.z)
                + self.radius * (right * p.x + up * p.y)
                + DVec3::Z * 1.65
        };
        let mut mesh = Mesh::default();
        let start = if met && self.digit != 1 {
            0.018 - if self.digit == 5 { 2.45 } else { 0.7 } / self.length
        } else {
            0.018
        };
        mesh.points.push(pose(DVec3::Z * start));
        let profile = if tuft { TUFT } else { SHAFT };
        for ab in profile.windows(2) {
            let [(ta, wa), (tb, wb)] = [ab[0], ab[1]];
            for k in 0..5 {
                let f = k as f64 / 5.;
                let (t, w) = (ta + (tb - ta) * f, wa + (wb - wa) * f);
                for j in 0..SEG {
                    mesh.points
                        .push(pose(self.section(t, w, j as f64 * PI / 24.)));
                }
            }
        }
        let end = mesh.points.len();
        let y = if tuft {
            -0.22
        } else if met {
            -0.085
        } else {
            0.
        };
        mesh.points.push(pose(DVec3::new(
            0.,
            y,
            if met || tuft { 1. } else { 0.958 },
        )));
        for j in 0..SEG {
            let k = (j + 1) % SEG;
            mesh.faces.push([0, j + 1, k + 1, 0]);
            for a in (1..end - SEG).step_by(SEG) {
                mesh.faces.push([a + j, a + SEG + j, a + SEG + k, a + k]);
            }
            let a = end - SEG;
            mesh.faces.push([a + j, end, a + k, a + j]);
        }
        mesh.smooth();
        mesh
    }
}

pub(super) fn generate(out: &mut Vec<(String, Surface)>) {
    use Kind::*;
    for (digit, start, base, dir, lengths, radii) in [
        (
            1,
            [273., -18., 806.],
            [0.58, -0.37, -0.80],
            [0.34, -0.35, -0.9],
            [46., 31., 0., 22.],
            [7.9, 7.4, 0., 6.8],
        ),
        (
            2,
            [258., -10., 809.],
            [0.18, -0.04, -1.],
            [0.09, -0.05, -1.],
            [68., 42., 24., 17.],
            [7.2, 7.3, 5.9, 5.1],
        ),
        (
            3,
            [244., -8., 808.],
            [0.04, 0., -1.],
            [0.015, -0.07, -1.],
            [65., 46., 28., 18.],
            [7.3, 7.6, 6., 5.1],
        ),
        (
            4,
            [231., -10., 808.],
            [-0.055, -0.04, -1.],
            [-0.055, -0.09, -1.],
            [58., 43., 26., 18.],
            [6.2, 6.6, 5.5, 4.9],
        ),
        (
            5,
            [219., -14., 808.],
            [-0.17, -0.10, -1.],
            [-0.15, -0.13, -1.],
            [53., 35., 18., 16.],
            [5.8, 5.9, 4.9, 4.5],
        ),
    ] {
        let mut pos = DVec3::from_array(start);
        let mut segment = 0;
        for kind in [Metacarpal, Proximal, Middle, Distal] {
            let length = lengths[kind as usize];
            if length == 0. {
                continue;
            }
            let ray = Ray {
                digit,
                kind,
                length,
                radius: radii[kind as usize],
            };
            let mut axis = DVec3::from_array(if segment == 0 { base } else { dir });
            if segment > 1 {
                axis.y -= 0.085 * (segment - 1) as f64;
            }
            axis = axis.normalize();
            let mesh = ray.build(pos, axis);
            for side in ["left", "right"] {
                out.push((
                    format!("{} {digit} - {side}", kind.name()),
                    mesh.surface(side == "left"),
                ));
            }
            pos += axis * (length + if segment == 0 { 2. } else { 1.1 });
            segment += 1;
        }
    }
}
