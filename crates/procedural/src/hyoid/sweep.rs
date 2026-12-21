//! Source contours in local millimetres. The corpus and the two greater
//! cornua have different frames and are joined only at the voxel stage.
use crate::{Surface, voxel};
use glam::{DVec3, Vec3};
use std::f64::consts::TAU;

pub(super) fn quad(mesh: &mut Surface, [a, b, c, d]: [u32; 4]) {
    let [p, q, r, s] = [a, b, c, d].map(|i| Vec3::from(mesh.vertices[i as usize]));
    if (q - p).cross(r - p).dot((r - p).cross(s - p)) < 0. {
        mesh.triangles.extend([[a, b, d], [b, c, d]]);
    } else {
        mesh.triangles.extend([[a, b, c], [a, c, d]]);
    }
}

pub(super) fn join(mesh: &mut Surface, start: u32, segments: u32, rows: u32, reverse: bool) {
    for row in 1..rows {
        let base = start + row * segments;
        for j in 0..segments {
            let a = base + j;
            let b = base + (j + 1) % segments;
            let face = if reverse {
                [a - segments, a, b, b - segments]
            } else {
                [a - segments, b - segments, b, a]
            };
            quad(mesh, face);
        }
    }
}

fn sweep(
    mesh: &mut Surface,
    segments: u32,
    rows: u32,
    reverse: bool,
    sample: impl Fn(u32, f64) -> Vec3,
) {
    let start = mesh.vertices.len() as u32;
    for i in 0..rows {
        for k in 0..segments {
            let angle = f64::from(k) * TAU / f64::from(segments);
            mesh.vertices.push(sample(i, angle).to_array());
        }
    }
    join(mesh, start, segments, rows, reverse);
    let end = start + (rows - 1) * segments;
    for mut ring in [
        (start..start + segments).rev().collect::<Vec<_>>(),
        (end..end + segments).collect(),
    ] {
        if reverse {
            ring[1..].reverse()
        }
        voxel::cap::close(mesh, ring);
    }
}

fn g(u: f64, width: f64) -> f64 {
    (-(u / width).powi(2)).exp()
}

pub(super) fn body(mesh: &mut Surface) {
    sweep(mesh, 72, 121, false, |i, a| {
        let x = -12.6 + f64::from(i) * 0.21;
        let u = x.abs() / 12.6;
        let power = |v: f64| v.abs().powf(0.72).copysign(v);
        let v = power(a.cos());
        let w = power(a.sin());
        let upper = 5.1 + 0.42 * g(u - 0.33, 0.19) - 0.32 * g(u, 0.14) + 0.16 * (u * 13.5).cos();
        let lower = -5.54 + 2.83 * u * u - 0.18 * (16. * u + 0.12 * x).sin() + 0.24 * g(u, 0.14);
        let z = 0.5 * ((upper + lower) + (upper - lower) * w);
        let slope = 1.1 + 0.92 * u * u + 0.09 * (0.66 * x).cos();
        let crest = (0.91 + 0.14 * (0.85 * x).cos()) * g(z - slope, 0.63);
        let median = (0.68 + 0.55 * (z - 0.2).tanh()) * g(x - 0.12 * z.sin(), 0.8);
        let fossae = 0.47 * g(x.abs() - 4.5, 3.4) * g(z + 1.25, 1.8);
        let mut y = 3.42 * u.powf(2.4) + (2.64 - 0.58 * u) * v + 0.28 * z + 0.045 * z * z;
        y -= (crest + median - fossae + 0.35 * g(z + 4. - 1.3 * u, 0.92)) * (-v).max(0.).powi(2);
        y -= 0.6 * v.max(0.).powi(2) * g(z, 2.9);
        DVec3::new(x, y, z).as_vec3()
    });
}

// Centre and both section radii at each source Catmull-Rom knot.
const KNOTS: [[f64; 5]; 12] = [
    [8.5, 1.94, 1., 0.49, 1.5],
    [11.6, 3.69, 1.16, 2.23, 3.48],
    [14.3, 5.6, 1.38, 2.76, 3.05],
    [17.55, 8.2, 1.82, 3.36, 2.57],
    [19.25, 11.14, 2.35, 3.26, 2.16],
    [19.85, 16.75, 2.75, 2.42, 1.66],
    [20.06, 22.2, 3.32, 1.84, 1.32],
    [19.6, 26.22, 4.14, 1.56, 1.18],
    [19., 28.4, 4.5, 1.62, 1.51],
    [18.2, 29.62, 4.9, 1.57, 1.76],
    [17.9, 30.65, 5.15, 0.92, 0.88],
    [17.7, 31.04, 5.22, 0.24, 0.25],
];

pub(super) fn greater(mesh: &mut Surface, side: f64) {
    let mut rows = Vec::new();
    for i in 0..KNOTS.len() - 1 {
        let controls = [i.saturating_sub(1), i, i + 1, (i + 2).min(KNOTS.len() - 1)];
        for j in 0..8 {
            let t = f64::from(j) / 8.;
            rows.push(std::array::from_fn(|k| {
                let [a, b, c, d] = controls.map(|index| KNOTS[index][k]);
                0.5 * (2. * b
                    + (c - a) * t
                    + (2. * a - 5. * b + 4. * c - d) * t * t
                    + (-a + 3. * b - 3. * c + d) * t * t * t)
            }));
        }
    }
    rows.push(*KNOTS.last().unwrap());
    let center = |i: usize| DVec3::from_slice(&rows[i]).as_vec3();
    // mathutils measures a vector in double precision and rounds its length
    // before multiplying by the reciprocal in single precision.
    let unit = |v: Vec3| v * (v.as_dvec3().length() as f32).recip();
    let frames: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(i, &[_, y, _, r, h])| {
            let t = unit(center((i + 1).min(rows.len() - 1)) - center(i.saturating_sub(1)));
            let a = unit(t.cross(Vec3::Z));
            let b = a.cross(t);
            let (s, c) = (0.28 * (0.16 * y).sin() + 0.1).sin_cos();
            (center(i), a, b, s, c, r, h)
        })
        .collect();
    sweep(mesh, 40, rows.len() as u32, side > 0., |i, angle| {
        let (origin, a, b, s, c, r, h) = frames[i as usize];
        let (w, v) = angle.sin_cos();
        let u = r * (v + 0.115 * w * w) * (0.98 + 0.05 * (3. * angle).sin());
        let z = h * w * (1. - 0.24 * v) + 0.18 * (2. * angle).cos();
        let mut p = origin + a * (u * c - z * s) as f32 + b * (u * s + z * c) as f32;
        p.x *= side as f32;
        p
    });
}
