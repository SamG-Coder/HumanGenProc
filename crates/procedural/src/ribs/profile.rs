//! Loft station positions are fractions of the arc. The study only reads the
//! cardinal samples of each superellipse, hence its radii are sufficient here.

use glam::{DVec2, dvec2};

fn stations(number: usize) -> Vec<[f64; 3]> {
    let level = [
        1., 1.12, 1., 1.06, 1.07, 1.10, 1.08, 1.05, 1.01, 0.94, 0.92, 0.83,
    ][number - 1];
    match number {
        1 => vec![
            [0., 4.4, 6.9],
            [0.06, 3.21, 4.85],
            [0.13, 3.72, 5.73],
            [0.28, 3.51, 7.24],
            [0.55, 3.32, 9.64],
            [0.72, 3.66, 10.52],
            [0.91, 4.73, 9.11],
            [1., 5.9, 10.25],
        ],
        2 => vec![
            [0., 4.4, 6.9],
            [0.041, 3.2, 4.83],
            [0.09, 3.91, 5.61],
            [0.24, 3.34, 6.32],
            [0.42, 3.73, 7.05],
            [0.54, 3.31, 8.15],
            [0.71, 2.79, 6.46],
            [0.88, 3.73, 7.6],
            [1., 5.21, 9.3],
        ],
        3..=10 => vec![
            [0., 4.4, 6.9],
            [0.027, 2.97, 4.48],
            [0.055, 3.28, 4.96],
            [0.125, 3.39, 5.37 * level],
            [0.23, 3.94, 6.94 * level],
            [0.38, 3.25, 7.28 * level],
            [0.54, 2.73, 7.64 * level],
            [0.72, 2.86, 6.49 * level],
            [0.88, 3.28, 7.25 * level],
            [0.955, 3.88, 7.82 * level],
            [1., 4.94, 9.53 * level],
        ],
        _ => vec![
            [0., 4.45, 6.93],
            [0.069, 3.62, 4.81],
            [0.24, 3.27, 6.12],
            [0.46, 3.12, 6.8 * level],
            [0.64, 2.85, 6.23 * level],
            [0.78, 2.82, 5.72 * level],
            [0.96, 2.06, 3.51 * level],
            [1., 1.85, 2.22 * level],
        ],
    }
}

// Shape-preserving cubic derivative, zero at a change of slope sign.
fn slope(left: f64, right: f64, h0: f64, h1: f64) -> f64 {
    if left * right <= 0. {
        return 0.;
    }
    let a = 2. * h1 + h0;
    let b = h1 + 2. * h0;
    (a + b) * left * right / (a * right + b * left)
}

pub(super) fn radii(number: usize, distances: &[f64]) -> Vec<DVec2> {
    let total = *distances.last().unwrap();
    let stations = stations(number);
    let heights: Vec<_> = stations.iter().map(|r| r[0] * total).collect();
    let values: Vec<_> = stations.iter().map(|r| dvec2(r[1], r[2])).collect();
    let spans: Vec<_> = heights.windows(2).map(|h| h[1] - h[0]).collect();
    let secants: Vec<_> = values
        .windows(2)
        .zip(&spans)
        .map(|(p, h)| (p[1] - p[0]) / *h)
        .collect();
    let mut slopes = vec![secants[0]];
    for (dirs, steps) in secants.windows(2).zip(spans.windows(2)) {
        slopes.push(dvec2(
            slope(dirs[0].x, dirs[1].x, steps[0], steps[1]),
            slope(dirs[0].y, dirs[1].y, steps[0], steps[1]),
        ));
    }
    slopes.push(*secants.last().unwrap());
    // The ring radii interpolate the 16 samples per span of the straight
    // loft. Directly evaluating a cubic at each ring would change the surface.
    let mut samples = Vec::with_capacity(16 * spans.len() + 1);
    for (j, &span) in spans.iter().enumerate() {
        for i in 0..16 {
            let t = i as f64 / 16.;
            let p = values[j]
                + (values[j + 1] - values[j]) * (t * t * (3. - 2. * t))
                + span * t * (1. - t) * ((1. - t) * slopes[j] - t * slopes[j + 1]);
            samples.push((heights[j] + span * t, p));
        }
    }
    samples.push((total, *values.last().unwrap()));
    let mut j = 0;
    distances
        .iter()
        .map(|&d| {
            while samples[j + 1].0 < d {
                j += 1;
            }
            let (a, p) = samples[j];
            let (b, q) = samples[j + 1];
            p + (q - p) * ((d - a) / (b - a))
        })
        .collect()
}
