//! PSN 511 thoracic vertebrae. Modelled distances and all construction
//! steps in thoracic.py are in millimetres until the final axis conversion.
use super::{retessellate, tessellate};
use crate::{Surface, decimate, voxel};
use glam::{DVec3, Vec3};
use std::f64::consts::TAU;

// Y and Z of the articulated vertebral body. Each row then specifies
// half-width, half-depth, half-height, waist scale, foramen sill, arch
// span, spinous reach, drop, half-thickness and superior facet centre X.
const Y: [f64; 12] = [18., 25., 32., 38., 43., 45., 45., 43., 39., 33., 26., 20.];
const Z: [f64; 12] = [
    1440., 1418., 1396., 1373., 1349., 1325., 1300., 1275., 1250., 1224., 1198., 1171.,
];

#[rustfmt::skip]
const SPEC:[[f64;10];12]=[
 [15.4,11.3, 8.7,0.93,16.1,12.2,60., 9., 4.6,16.5],
 [14.8,11.7, 9.0,0.91,16.7,11.9,60.,14., 4.3,14.3],
 [14.4,12.0, 9.2,0.89,17.0,11.5,58.,18., 4.2,13.8],
 [14.2,12.5, 9.6,0.87,17.5,11.3,57.,21., 4.1,13.5],
 [14.7,12.9, 9.9,0.86,18.0,11.2,56.,25., 4.0,13.1],
 [15.1,13.3,10.2,0.85,18.4,11.1,55.,27., 4.0,12.7],
 [15.8,13.8,10.4,0.86,18.9,11.2,56.,28., 4.1,12.6],
 [16.5,14.2,10.6,0.87,19.3,11.4,58.,26., 4.2,12.8],
 [17.6,14.7,10.8,0.87,20.1,11.9,59.,22., 4.3,13.0],
 [18.7,15.3,11.2,0.88,20.8,12.4,61.,17., 4.6,13.4],
 [20.0,15.8,11.6,0.90,21.5,12.9,62.,12., 5.0,13.8],
 [21.7,16.2,12.0,0.92,22.2,13.3,63., 7., 5.4,14.2],
];

fn g(x: f64, width: f64) -> f64 {
    (-(x / width).powi(2)).exp()
}
fn soft(x: f64, w: f64) -> f64 {
    if x.abs() >= w {
        x.max(0.)
    } else {
        (x + w).powi(2) / (4. * w)
    }
}
fn joint(j: usize) -> (f64, f64) {
    (
        (Y[j - 1] + Y[j]) * 0.5 + (SPEC[j - 1][4] + SPEC[j][4]) * 0.5 + 3.75,
        (Z[j] + Z[j - 1]) * 0.5 - 0.4,
    )
}

// Articulate the adjoining levels on shared, oblique joint planes.
// The C7–T1 and T12–L1 interfaces have their own facet orientations.
fn fit(i: usize, p: DVec3) -> DVec3 {
    let [mut x, mut y, mut z] = p.to_array();
    let [_, b, _, _, m, _, reach, ..] = SPEC[i];
    let a = x.abs();
    for (j, sign) in [(i, 1.), (i + 1, -1.)] {
        if j == 0 {
            if !(8. ..=25.).contains(&y) || a < 9. {
                continue;
            }
            let u = y + Y[i] - 30.575;
            let w = z + Z[i] - 1451.4;
            let r = (a - 16.5).hypot(u * 0.5864 - w * 0.81);
            let t = soft(
                0.81 * u + 0.5864 * w + 0.58 + 0.21 * (r / 5.).min(1.).powi(2)
                    - 1.12 * (r - 6.3).max(0.).powi(2),
                0.6,
            );
            y -= t * 0.81;
            z -= t * 0.5864;
        } else if j == 12 {
            let u = y + Y[i] - 48.;
            let w = z + Z[i] - 1157.;
            if u.abs() > 12. || !(-8. ..=10.).contains(&w) {
                continue;
            }
            let limit = 10.84 - 0.021 * u * u - 0.009 * w * w
                + 0.95 * (u.abs() - 6.8).max(0.).powi(2)
                + 0.92 * (w - 6.4).max(0.).powi(2);
            x = (a - soft(a - limit, 0.85)).max(0.).copysign(x);
        } else if y >= b - 2. && y < m + 18. {
            let (cy, cz) = joint(j);
            let dx = a - SPEC[j][9];
            let dy = y + Y[i] - cy;
            let slope = if j < 10 { 0.12 } else { -0.07 };
            let step = (-2.1 * (dy + slope * dx)).clamp(-4.6, 4.6);
            let rad = ((8. - dx.abs()) * 0.5).clamp(0., 1.) * ((9. - dy.abs()) * 0.5).clamp(0., 1.);
            let limit = cz + step * rad;
            z -= sign
                * soft((z + Z[i] - limit) * sign + 0.65 + 0.42 * rad, 0.57)
                * ((m + 18. - y) / 7.).clamp(0., 1.);
        }
    }
    if y < 12. && a > 10. && z > -4. {
        let center = if i == 0 || i >= 9 { 2. } else { 6. };
        x -= ((if i < 2 { 0.98 } else { 0.65 }) * g(y - 6., 4.4) * g(z - center, 6.)).copysign(x);
    }
    if y > m + 9. {
        x += 0.36 * ((i + 1) as f64).sin() * g(y - reach, 17.);
    }
    DVec3::new(x, y + Y[i], z + Z[i])
}

struct Loft {
    i: usize,
    mesh: Surface,
}

impl Loft {
    fn vertex(&mut self, p: DVec3) {
        self.mesh.vertices.push(fit(self.i, p).as_vec3().to_array());
    }

    fn section(&mut self, rows: &[DVec3], n: usize, reverse: bool) {
        let offset = self.mesh.vertices.len() as u32;
        for &p in rows {
            self.vertex(p);
        }
        let count = n as u32;
        for j in 0..(rows.len() / n - 1) as u32 {
            for k in 0..count {
                let a = offset + j * count + k;
                let b = offset + j * count + (k + 1) % count;
                let quad = if reverse {
                    [a, a + count, b + count, b]
                } else {
                    [a, b, b + count, a + count]
                };
                let (first, second) = tessellate(&self.mesh.vertices, quad);
                self.mesh.triangles.extend([first, second]);
            }
        }
        for start in [0, rows.len() - n] {
            let avg = rows[start..start + n]
                .iter()
                .map(|p| p.as_vec3())
                .sum::<Vec3>()
                * (1. / n as f32);
            let center = self.mesh.vertices.len() as u32;
            self.vertex(avg.as_dvec3());
            let first = offset + start as u32;
            for k in 0..count {
                let a = first + k;
                let b = first + (k + 1) % count;
                self.mesh.triangles.push(if (start == 0) != reverse {
                    [a, center, b]
                } else {
                    [a, b, center]
                });
            }
        }
    }

    fn body(&mut self) {
        let i = self.i;
        let [a, b, h, wa, ..] = SPEC[i];
        let exponent = [
            2.65, 2.5, 2.38, 2.32, 2.28, 2.26, 2.24, 2.26, 2.3, 2.34, 2.38, 2.46,
        ][i];
        let controls = [
            [-1., 0.978, 0.968],
            [-0.94, 1., 1.],
            [-0.86, 0.998, 0.996],
            [-0.73, 0.954, 0.961],
            [-0.33, wa + 0.02, 0.913],
            [0., wa, 0.899],
            [0.44, wa + 0.026, 0.924],
            [0.77, 0.971, 0.966],
            [0.9, 1.01, 1.],
            [1., 0.982, 0.983],
        ]
        .map(|[z, r, q]| [z * h, a * r, b * q]);
        const N: usize = 156;
        let outline: [_; N] = std::array::from_fn(|k| {
            let angle = TAU * k as f64 / N as f64;
            let x = angle.sin();
            let y = -angle.cos();
            let scale = (x.abs().powf(exponent) + y.abs().powf(exponent)).powf(-1. / exponent);
            (angle, x * scale, y * scale)
        });
        let mut points = Vec::with_capacity(N * 121);
        let mut row = |[z, w, d]: [f64; 3], n: usize, side: i32| {
            let f = n as f64 / 34.;
            for &(t, u, v) in &outline {
                points.push(sculpt(i, DVec3::new(u * w * f, v * d * f, z), t, f, side));
            }
        };
        for k in 1..34 {
            row(controls[0], k, -1);
        }
        for j in 0..9 {
            for k in 0..6 {
                row(profile(&controls, j, k as f64 / 6.), 34, 0);
            }
        }
        row(controls[9], 34, 0);
        for k in (1..34).rev() {
            row(controls[9], k, 1);
        }
        self.section(&points, N, false);
    }
}

// A monotone Hermite section. The two ends use their adjacent secant.
fn profile(ctrl: &[[f64; 3]], j: usize, t: f64) -> [f64; 3] {
    let h = |n: usize| ctrl[n + 1][0] - ctrl[n][0];
    std::array::from_fn(|a| {
        let derivative = |n: usize| (ctrl[n + 1][a] - ctrl[n][a]) / h(n);
        let slope = |n: usize| {
            if n == 0 {
                return derivative(0);
            }
            if n + 1 == ctrl.len() {
                return derivative(n - 1);
            }
            let (prev, next) = (derivative(n - 1), derivative(n));
            if prev * next <= 0. {
                return 0.;
            }
            let (l, r) = (2. * h(n) + h(n - 1), h(n) + 2. * h(n - 1));
            (l + r) * prev * next / (l * next + r * prev)
        };
        ctrl[j][a]
            + (ctrl[j + 1][a] - ctrl[j][a]) * (t * t * (3. - 2. * t))
            + h(j) * t * (1. - t) * ((1. - t) * slope(j) - t * slope(j + 1))
    })
}

fn sculpt(i: usize, p: DVec3, t: f64, r: f64, side: i32) -> DVec3 {
    let [a, b, h, ..] = SPEC[i];
    let [mut x, mut y, mut z] = p.to_array();
    let idx = i as f64;
    let yy = y / b;
    x *= 1.
        + (0.12 - 0.005 * idx) * yy
        + 0.016 * (t * 5. + idx).sin() * r
        + 0.013 * (8. * t - z * 0.63).cos() * r;
    y = y - (0.15 + 0.01 * idx) * b * yy.max(0.).powi(4) * g(x, a * 0.5)
        + 0.22 * r * (t * 6. + idx + z * 0.48).sin();
    let damaged = (i == 10 && z < 0.) || (i == 11 && z > 0.);
    let severity = if damaged {
        ((z / h).abs() - 0.56).max(0.) / 0.44
    } else {
        0.
    };
    if damaged {
        let wave = 0.34 * (15. * t + idx).cos()
            + 0.39 * (23. * t + 1.51 * idx).sin()
            + 0.31 * (32. * t - 1.737 * idx).cos()
            + 0.42 * (11. * t + 0.14 * idx).sin();
        z += severity.powf(1.1) * r.powi(3) * wave * 0.68;
        x += severity.powf(2.2) * r * 0.19 * (15. * t).sin();
        y += severity.powf(1.6) * r * 0.16 * (16. * t).cos();
    }
    if side == 0 {
        let mut tread = 0.;
        for k in 0..15 {
            let k = k as f64;
            let center =
                (0.48 + 0.18 * (idx * 5. + k * 1.108).sin()) * h * (k * 5.41 + idx * 0.556).sin();
            let arc = TAU * (k + 0.31 * (2.91 * k + idx * 0.53).sin()) / 15.;
            tread += (1.03 + 0.32 * (idx + k * 1.74).cos())
                * g(z - center, 0.84)
                * g(2. * ((t - arc) * 0.5).sin(), 0.061);
        }
        if damaged {
            tread += severity
                * 0.25
                * ((t * 26. + idx).sin() * (z * 2.85 + t * 5.).cos())
                    .max(0.)
                    .powi(2);
        }
        x -= t.sin() * tread;
        y += t.cos() * tread;
        y += 0.55 * (g(x - 3.7, 1.25) + g(x + 3.7, 1.25)) * g(z, 0.92) * yy.min(0.).powi(2);
    }
    z += 0.025 * y
        + 0.15 * (t * 5. + idx).sin() * r
        + 0.1 * (8. * t).cos() * r
        + 0.018 * x * idx.cos();
    if side != 0 {
        let s = side as f64;
        z += s
            * (-0.57 * (1. - r * r) - 0.48 * g(r - 0.77, 0.070)
                + 0.56 * g(r - 0.915, 0.068)
                + 0.1 * (2. * x).sin() * (1.5 * y).cos() * (1. - r));
        if i >= 6 && side == if i % 2 == 1 { -1 } else { 1 } {
            z -= s
                * (2.65 * g(x - 2. * idx.sin() + 0.26 * y, 3.25) * g(y - 1., 2.35)
                    + 0.95 * g(x + 1., 2.5) * g(y - 1.75, 1.5));
        }
        if matches!((i, side), (10, -1) | (11, 1)) {
            for j in 0..49 {
                let j = j as f64;
                let xx = a * (0.47 + 0.22 * (j * 4.).sin()) * (j * 7.48).cos();
                let yy = b * 0.66 * (j * 7.48).sin();
                z -= s * (1.43 + 0.51 * (j * 3.5).sin()) * g(x - xx, 1.13) * g(y - yy, 1.14);
            }
            z += s
                * 0.85
                * g(r - 0.89, 0.081)
                * ((t * 27. + idx).sin() + 0.23 * (t * 11.).cos())
                    .max(0.)
                    .powi(3);
        }
    }
    if damaged {
        z = z.abs().min(if i == 10 { 13.12 } else { 13.45 }).copysign(z);
    }
    DVec3::new(x, y, z)
}

// Blender normalizes these section frames with double precision length
// accumulation, then a single precision reciprocal and scale.
fn unit(v: Vec3) -> Vec3 {
    v * (v.as_dvec3().length() as f32).recip()
}

fn signed_power(x: f64, exponent: f64) -> f64 {
    x.abs().powf(exponent).copysign(x)
}

fn vec3([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3::new(x as f32, y as f32, z as f32)
}

impl Loft {
    // A section is (x, y, z, half-width, half-height, dorsal widening).
    fn sweep(&mut self, rows: &[[f64; 6]], up: Vec3, exponent: f64) {
        let center = |n: usize| {
            let [x, y, z, ..] = rows[n];
            vec3([x, y, z])
        };
        let mut points = Vec::with_capacity(32 * rows.len());
        for (k, &[_, _, _, width, height, flare]) in rows.iter().enumerate() {
            let d = center((k + 1).min(rows.len() - 1)) - center(k.saturating_sub(1));
            let u = unit(d.cross(up));
            let m = unit(u.cross(d));
            for j in 0..32 {
                let a = j as f64 * TAU / 32.;
                let du = width * signed_power(a.cos(), exponent) * (1. + flare * a.sin());
                let dm = height * signed_power(a.sin(), exponent);
                points.push((center(k) + u * du as f32 + m * dm as f32).as_dvec3());
            }
        }
        self.section(&points, 32, true);
    }

    fn oval(&mut self, center: Vec3, normal: Vec3, right: Vec3, [rx, rz, depth, dip]: [f64; 4]) {
        let n = unit(normal);
        let r = unit(right - n * right.dot(n));
        let u = r.cross(n);
        let mut points = Vec::with_capacity(440);
        for (radius, off) in [
            (0.24, -depth),
            (0.64, -depth * 0.87),
            (0.9, -depth * 0.63),
            (1., -depth * 0.36),
            (1.02, -1.1),
            (0.96, -0.22),
            (0.83, 0.),
            (0.72, -0.025),
            (0.55, -0.4 * dip),
            (0.3, -0.8 * dip),
            (0.08, -dip),
        ] {
            for j in 0..40 {
                let a = TAU * j as f64 / 40.;
                let dr = rx * radius * signed_power(a.cos(), 0.91) * (1. + 0.08 * a.sin());
                let du = rz * radius * signed_power(a.sin(), 0.9);
                points.push((center + r * dr as f32 + u * du as f32 + n * off as f32).as_dvec3());
            }
        }
        self.section(&points, 40, true);
    }

    fn seat(&mut self, j: usize, s: f64, superior: bool) {
        let i = self.i;
        let ([cx, cy, cz], [nx, ny, nz], rx, rz) = match j {
            0 => ([16.5, 30.15, 1451.1], [0., 0.81, 0.5864], 4.4, 4.25),
            12 => ([10.71, 48., 1157.], [-1., 0.06, 0.06], 5.3, 4.4),
            _ => {
                let (y, z) = joint(j);
                (
                    [SPEC[j][9], y, z],
                    [
                        if j < 10 { 0.1 } else { -0.06 },
                        0.93,
                        if j < 9 { 0.36 } else { 0.29 },
                    ],
                    5.25,
                    5.4,
                )
            }
        };
        let mut n = unit(vec3([s * nx, ny, nz]));
        let mut p = vec3([s * cx, cy - Y[i], cz - Z[i]]);
        if !superior {
            n = -n;
        }
        if j != 0 && j != 12 {
            p -= 0.42 * n;
        }
        let right = if j < 12 { Vec3::X } else { Vec3::Y };
        self.oval(p, n, right, [rx, rz, 5.2, 0.22]);
        let start = vec3([
            s * (SPEC[i][5] + 0.75),
            SPEC[i][4] + 3.5,
            if superior { 3. } else { -3. },
        ]);
        let end = p - 2.7 * n;
        let mid = start * (1. - 0.56_f32) + end * 0.56;
        let row = |c: Vec3, r, t| {
            let [x, y, z] = c.as_dvec3().to_array();
            [x, y, z, r, t, 0.]
        };
        self.sweep(
            &[
                row(start, 5.4, 4.8),
                row(mid, 4.8, 3.7),
                row(end, 3.8, 2.65),
            ],
            right,
            0.8,
        );
    }

    fn arch(&mut self, s: f64) {
        let i = self.i;
        let [_, b, h, _, m, u, ..] = SPEC[i];
        let idx = i as f64;
        let w = 3.85 + 0.088 * idx + 0.55 * g(idx, 2.);
        // The pedicle bridges the lateral pillar and the body. The
        // laminar blade turns back to meet the root of the spinous process.
        self.sweep(
            &[
                [s * (u - 2.), b - 6., 1.9, w + 1.5, 6.6, 0.],
                [s * (u - 0.3), b - 1., 2.3, w + 0.5, 6.9, 0.],
                [s * u, m - 2., 2.9, w, 5.55, 0.],
                [s * (u + 1.), m + 2., 1.7, w + 1.35, 7.2, 0.],
                [s * (u + 2.), m + 5., 1., w + 1., 6., 0.],
            ],
            Vec3::Z,
            0.8,
        );
        self.sweep(
            &[
                [s * (u + 3.), m + 1., 1.5, 4.25, 7., 0.],
                [s * u, m + 5.1, 1.1, 4.55, 8.25, 0.],
                [s * 7.7, m + 9., -0.15, 3.55, 8.7, 0.],
                [s * 4.5, m + 10.6, -0.82, 3.1, 9.05, 0.],
                [0., m + 11.45, -1.7, 3.8, 8.85, 0.],
            ],
            Vec3::Z,
            0.8,
        );
        self.seat(i, s, true);
        self.seat(i + 1, s, false);
        let x = [14., 14., 14., 14., 14., 15., 15., 16., 17., 18., 19., 20.][i];
        let full = i == 0 || i >= 9;
        self.oval(
            vec3([s * (x + 0.05), 6., if full { 2. } else { 6. }]),
            vec3([s * 0.94, -0.27, 0.09]),
            Vec3::Y,
            [4.45, if full { 4.75 } else { 3.8 }, 5., 0.48],
        );
        if i < 8 {
            self.oval(
                vec3([s * (x - 0.38), 6.3, -h + 1.7]),
                vec3([s * 0.9, -0.26, -0.33]),
                Vec3::Y,
                [3.3, 2.2, 4.6, 0.3],
            );
        }
        if i < 10 {
            let tx = 34. - idx;
            self.sweep(
                &[
                    [s * (u + 0.7), m + 1., 2.3, 4.7, 6.9, 0.],
                    [s * (u + 4.2), m + 5.2, 3.2, 5.5, 6.55, 0.],
                    [s * (tx - 6.), 26., 3.4, 4.25, 4.36, 0.],
                    [s * (tx - 2.7), 28.4, 3.6, 5.54, 5.55, 0.],
                    [s * (tx + 2.), 29.5, 3.5, 5.1, 5.75, 0.],
                    [s * (tx + 4.5), 29.95, 3.8, 3.6, 4.7, 0.],
                    [s * (tx + 5.45), 30.3, 4.6, 1.25, 2.1, 0.],
                ],
                Vec3::Z,
                0.8,
            );
            self.oval(
                vec3([s * tx, 23.95, 3.]),
                vec3([s * 0.08, -1., 0.08]),
                Vec3::X,
                [4.56, 4.65, 5.8, 0.88],
            );
        } else {
            let tx = if i == 10 { 23.3 } else { 21.7 };
            self.sweep(
                &[
                    [s * 12., m, 2., 4.4, 7.3, 0.],
                    [s * 17., m + 3., 2., 5.25, 6.45, 0.],
                    [s * (tx - 1.), m + 4., 2., 4.3, 4.7, 0.],
                    [s * tx, m + 4., 2., 2.75, 3.5, 0.],
                ],
                Vec3::Z,
                0.8,
            );
            for [x, y, z] in [
                [17., m + 7.8, 7.],
                [tx + 0.4, m + 4.4, 1.65],
                [18.5, m + 5.3, -3.6],
            ] {
                self.oval(
                    vec3([s * x, y, z]),
                    vec3([s * 0.62, 0.71, if z > 0. { 0.55 } else { -0.55 }]),
                    Vec3::X,
                    [3., 3.85, 5.4, 0.08],
                );
            }
        }
    }

    fn spinous(&mut self) {
        let [_, _, _, _, m, _, reach, drop, th, _] = SPEC[self.i];
        let root = m + 11.;
        let at = |f: f64, z: f64, r, t, w| {
            [
                0.28 * (self.i as f64).sin() * f,
                root + (reach - root) * f,
                -z,
                r,
                t,
                w,
            ]
        };
        self.sweep(
            &[
                at(-0.11, 1.35, 6.35, 8.25, -0.32),
                at(0.08, 2.15, 6.3, 8.65, -0.37),
                at(0.27, drop * 0.20, th + 1.45, 7.72, -0.29),
                at(0.49, drop * 0.41, th + 0.42, 6.12, -0.38),
                at(0.74, drop * 0.813, th - 0.42, 4.5, -0.36),
                at(0.885, drop * 0.966, th - 0.22, 4.44, -0.24),
                at(0.96, drop, th - 0.35, 3.93, -0.12),
                at(1., drop - 0.38, th - 1.4, 2.8, -0.14),
                at(1.026, drop - 0.88, 1.1, 1.44, -0.09),
            ],
            Vec3::Z,
            0.86,
        );
    }
}

fn shell(i: usize) -> Surface {
    let mut loft = Loft {
        i,
        mesh: Surface {
            vertices: Vec::new(),
            triangles: Vec::new(),
        },
    };
    loft.body();
    loft.arch(1.);
    loft.arch(-1.);
    loft.spinous();
    loft.mesh
}

// Remeshing overlapping shells can leave tiny closed air pockets. Keep
// the order of all surviving vertices, quads and edges when deleting them.
fn remove_pockets((vertices, faces, edges): &mut voxel::QuadMesh) {
    fn root(parent: &mut [usize], mut n: usize) -> usize {
        while parent[n] != n {
            parent[n] = parent[parent[n]];
            n = parent[n];
        }
        n
    }
    let mut parent: Vec<_> = (0..vertices.len()).collect();
    let mut size = vec![1; vertices.len()];
    for &[a, b] in edges.iter() {
        let mut a = root(&mut parent, a as usize);
        let mut b = root(&mut parent, b as usize);
        if a == b {
            continue;
        }
        if size[a] < size[b] {
            std::mem::swap(&mut a, &mut b);
        }
        parent[b] = a;
        size[a] += size[b];
    }
    let mut ids = vec![u32::MAX; vertices.len()];
    let mut kept = 0usize;
    for (i, id) in ids.iter_mut().enumerate() {
        if size[root(&mut parent, i)] >= 100 {
            *id = kept as u32;
            vertices[kept] = vertices[i];
            kept += 1;
        }
    }
    if kept == vertices.len() {
        return;
    }
    vertices.truncate(kept);
    faces.retain_mut(|f| {
        *f = f.map(|v| ids[v as usize]);
        f[0] != u32::MAX
    });
    edges.retain_mut(|e| {
        *e = e.map(|v| ids[v as usize]);
        e[0] != u32::MAX
    });
}

fn relief(i: usize, p: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = p.map(f64::from);
    let [_, b, _, _, m, ..] = SPEC[i];
    let ly = y - Y[i];
    let lz = z - Z[i];
    let idx = i as f64;
    let ax = x.abs();
    let texture = 0.124
        * (0.74 * x + 0.26 * ly + idx).sin()
        * (0.88 * ly - 0.27 * lz).cos()
        * (0.72 * lz + 0.52 * x).sin()
        + 0.086 * (1.65 * x + 0.46 * idx).sin() * (0.89 * ly + 0.33 * x).cos() * (1.62 * lz).cos();
    let scale = texture * (1. - 0.8 * g(lz.abs() - 10., 4.) * g(ly - m, 7.));
    let normal = vec3([
        0.74 * (x * 0.39).sin(),
        0.84 * (ly * 0.52).cos(),
        0.86 * (lz * 0.34).cos(),
    ]);
    let mut v = Vec3::from(p) + normal * scale as f32;
    let add = |value: &mut f32, amount: f64| *value = (f64::from(*value) + amount) as f32;
    if i < 10 && ax > 18. && ly > 26. {
        let dx = ax - (34. - idx);
        let amount = ((ly - 26.) / 5.).min(1.) * ((ax - 18.) / 5.).min(1.);
        let attachment = 0.91 * g(dx - 1., 2.9) * g(lz - 6.3, 1.9)
            - 0.54 * g(dx + 1., 2.8) * g(lz - 2., 1.96)
            + 0.41 * g(dx + 2.5, 1.4) * g(lz + 0.5, 2.5)
            + 0.17 * (1.2 * x + 0.73 * lz + 0.49 * idx).sin();
        add(&mut v.y, 0.39 * amount * attachment);
        add(
            &mut v.z,
            0.44 * amount
                * (0.61 * (0.48 * dx + 0.41 * idx).sin() + 0.135 * (2.33 * x + 0.58 * ly).sin()),
        );
    }
    if i != 8 && ax < 8. && ly > m + 11. {
        let f = ((ly - m - 11.) / 8.).min(1.) * ((8. - ax) * 0.5).min(1.);
        add(
            &mut v.z,
            f * (0.16 * (2.68 * x + 0.27 * ly - idx * 0.38).sin()
                + 0.16 * (1.01 * x - 0.12 * ly).cos()),
        );
        add(&mut v.x, f * 0.15 * (1.98 * lz + 0.7 * ly).sin());
    }
    if ly < 0. {
        add(
            &mut v.y,
            (-ly / 6.).min(1.)
                * 0.13
                * (1.6 * x + 0.35 * ly + idx).cos()
                * (0.45 * lz + 0.23 * idx).sin(),
        );
    }
    if ax > 6. && ly > b - 2. && i < 11 {
        let limit = fit(i, DVec3::new(x, ly, lz)).z;
        add(&mut v.z, 0.54 * (limit - z));
    }
    if matches!(i, 0 | 4) && ax > 5. {
        let (amp, center) = if i == 0 { (2.35, 2.) } else { (0.65, 7.) };
        let d = amp * g(ly - 6., 5.7) * g(lz - center, 7.1);
        add(&mut v.x, -(d * ((ax - 5.) / 7.).min(1.)).copysign(x));
    }
    v.to_array()
}

pub(super) fn build(i: usize) -> (Surface, Vec<u32>) {
    let raw = shell(i);
    let spacing = if i < 10 { 0.302 } else { 0.355 };
    let mut combined = voxel::remesh(&raw.vertices, &raw.triangles, spacing, false);
    remove_pockets(&mut combined);
    let (mut vertices, quads, edges) = combined;
    voxel::smooth(&mut vertices, &edges, 0.58, 4);
    let ratio = (28_700. / quads.len() as f64).min(0.91) as f32;
    let (mut mesh, polygons, edges) =
        decimate::collapse_quads_retain_edges(vertices, quads, edges, ratio);
    for p in &mut mesh.vertices {
        *p = relief(i, *p);
    }
    if i < 3 {
        voxel::smooth(&mut mesh.vertices, &edges, 0.35, 3);
    }
    retessellate(&mut mesh, &polygons);
    (mesh, polygons)
}
