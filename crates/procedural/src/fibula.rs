//! Fibulae of the approved PSN511 standing assembly, in their original order.
//! PSN511/model/LFi.py and the PSN511/checks/RFi/edit.py revision of RFi.py
//! provide independent models. The later RFi.py differs at both joints.

use crate::Surface;
use std::f64::consts::{FRAC_PI_2, TAU};

mod left;
mod perlin;
mod right;
mod stations;

pub fn generate() -> Vec<(String, Surface)> {
    vec![
        ("Fibula - left".to_owned(), left::surface()),
        ("Fibula - right".to_owned(), right::surface()),
    ]
}

fn ramp(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn gaussian(x: f64, width: f64) -> f64 {
    (-(x / width).powi(2)).exp()
}

// Four-station cubic interpolation with secants in physical height.
fn section(rows: &[[f64; 5]], i: usize, t: f64) -> [f64; 5] {
    let prev = rows[i.saturating_sub(1)];
    let a = rows[i];
    let b = rows[i + 1];
    let next = rows[(i + 2).min(rows.len() - 1)];
    std::array::from_fn(|j| {
        let start = (b[j] - prev[j]) / (b[0] - prev[0]);
        let end = (next[j] - a[j]) / (next[0] - a[0]);
        a[j] + (b[j] - a[j]) * ramp(t)
            + (b[0] - a[0]) * t * (1.0 - t) * ((1.0 - t) * start - t * end)
    })
}

fn angle(i: usize, segments: usize) -> f64 {
    i as f64 * TAU / segments as f64 - FRAC_PI_2
}

// The source loft's quads all split on the first-to-third corner diagonal.
fn quad(triangles: &mut Vec<[u32; 3]>, [a, b, c, d]: [u32; 4]) {
    triangles.extend([[a, b, c], [a, c, d]]);
}

fn loft(segments: usize, rings: usize) -> Vec<[u32; 3]> {
    let mut triangles = Vec::with_capacity(2 * segments * (rings + 1));
    let n = segments as u32;
    for i in 0..(rings - 1) as u32 {
        for j in 0..n {
            let a = i * n + j;
            let b = i * n + (j + 1) % n;
            quad(&mut triangles, [a, b, b + n, a + n]);
        }
    }
    triangles
}

// Mesh creation precedes adjust.py's standing shift of 24 mm to each side.
// Neither fibula is listed in the transverse calibration measurements.
fn standing([x, y, z]: [f64; 3], shift: f32) -> [f32; 3] {
    [x as f32 + shift, z as f32, -y as f32].map(|v| (f64::from(v) / 1000.0) as f32)
}

#[cfg(test)]
mod tests;
