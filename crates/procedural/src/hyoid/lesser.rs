//! Posteromedially inclined lesser cornua. The vertical controls specify
//! width and the front and back boundaries, with an independent X centre.
use super::sweep::{join, quad};
use crate::Surface;
use glam::DVec3;
use std::f64::consts::TAU;

const PROFILE: [[f64; 5]; 6] = [
    [1.1, 1.41, 2.91, 5.75, 12.33],
    [3.2, 1.83, 3.43, 7.47, 13.19],
    [4.66, 1.42, 3.98, 7.17, 13.8],
    [6.3, 0.88, 4.65, 6.6, 14.11],
    [7.84, 0.58, 5.01, 6.31, 13.97],
    [8.16, 0.21, 5.44, 5.91, 13.81],
];

// Monotone cubic with endpoint secants and harmonic interior tangents.
fn sample(values: [f64; 6], i: usize, t: f64) -> f64 {
    let h = |k: usize| PROFILE[k + 1][0] - PROFILE[k][0];
    let d = |k: usize| (values[k + 1] - values[k]) / h(k);
    let slope = |k: usize| {
        if k == 0 || k == values.len() - 1 {
            return d(k.min(values.len() - 2));
        }
        let (s, r) = (d(k - 1), d(k));
        if s * r <= 0. {
            return 0.;
        }
        let a = 2. * h(k) + h(k - 1);
        let b = h(k) + 2. * h(k - 1);
        (a + b) * s * r / (a * r + b * s)
    };
    values[i]
        + (values[i + 1] - values[i]) * t * t * (3. - 2. * t)
        + h(i) * t * (1. - t) * ((1. - t) * slope(i) - t * slope(i + 1))
}

pub(super) fn build(mesh: &mut Surface, side: f64) {
    let start = mesh.vertices.len() as u32;
    let mut rings = Vec::new();
    for row in 0..=30 {
        let i = (row / 6).min(4);
        let t = (row - 6 * i) as f64 / 6.;
        let z = PROFILE[i][0] * (1. - t) + PROFILE[i + 1][0] * t;
        let x = side * sample(PROFILE.map(|s| s[4]), i, t);
        let y = sample(PROFILE.map(|s| 0.5 * (s[2] + s[3])), i, t);
        let rx = sample(PROFILE.map(|s| s[1]), i, t);
        let ry = sample(PROFILE.map(|s| 0.5 * (s[3] - s[2])), i, t);
        let ring: [DVec3; 32] = std::array::from_fn(|k| {
            let (s, c) = (k as f64 * TAU / 32.).sin_cos();
            DVec3::new(x + s * rx, y - c * ry, z)
        });
        mesh.vertices.extend(ring.map(|p| p.as_vec3().to_array()));
        rings.push(ring);
    }
    join(mesh, start, 32, 31, false);
    cap(mesh, &rings[0], start, true);
    cap(mesh, &rings[30], start + 30 * 32, false);
}

// Solve the 7 by 7 interior Dirichlet problem to double precision before
// quantizing the entire cap to the source mesh's single precision.
fn cap(mesh: &mut Surface, ring: &[DVec3; 32], base: u32, reversed: bool) {
    let mut xyz = [[DVec3::ZERO; 9]; 9];
    let mut ids = [[0u32; 9]; 9];
    for k in 0..32 {
        let (r, c) = match k / 8 {
            0 => (0, k),
            1 => (k - 8, 8),
            2 => (8, 24 - k),
            _ => (32 - k, 0),
        };
        let index = if reversed { 31 - k } else { k };
        ids[r][c] = base + index as u32;
        xyz[r][c] = ring[index];
    }
    for _ in 0..256 {
        for r in 1..8 {
            for c in 1..8 {
                xyz[r][c] = (xyz[r - 1][c] + xyz[r + 1][c] + xyz[r][c - 1] + xyz[r][c + 1]) * 0.25;
            }
        }
    }
    for r in 1..8 {
        for c in 1..8 {
            ids[r][c] = mesh.vertices.len() as u32;
            mesh.vertices.push(xyz[r][c].as_vec3().to_array());
        }
    }
    for rows in ids.windows(2) {
        for c in 0..8 {
            quad(
                mesh,
                [rows[0][c], rows[0][c + 1], rows[1][c + 1], rows[1][c]],
            );
        }
    }
}
