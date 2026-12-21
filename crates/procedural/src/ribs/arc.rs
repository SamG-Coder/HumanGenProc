//! The paired centreline is in the study's standing coordinate frame, in mm.

use super::{gaussian as g, smooth};
use glam::{DVec3, dvec3};
use std::f64::consts::PI;

pub(super) struct Arc {
    pub points: Vec<DVec3>,
    pub distances: Vec<f64>,
    pub head_z: f64,
    pub neck: f64,
    pub bend: f64,
}

fn landmarks(number: usize) -> Vec<DVec3> {
    let n = number - 1;
    let i = number as f64;
    let y = [18., 25., 32., 38., 43., 45., 45., 43., 39., 33., 26., 20.][n];
    let z = [
        1440., 1418., 1396., 1373., 1349., 1325., 1300., 1275., 1250., 1224., 1198., 1171.,
    ][n];
    let head = [18., 18., 18., 18., 18., 19., 19., 20., 21., 22., 23., 24.][n] + 1.45;
    let start = dvec3(
        head,
        y + 6.,
        z + if (2..=9).contains(&number) { 6. } else { 2. },
    );
    if number == 11 {
        return vec![
            start,
            dvec3(45., 46., 1195.),
            dvec3(74., 68., 1186.),
            dvec3(109., 67., 1176.),
            dvec3(126., 35., 1155.),
            dvec3(125., -6., 1138.),
        ];
    }
    if number == 12 {
        return vec![
            start,
            dvec3(43., 39., 1167.),
            dvec3(63., 47., 1155.),
            dvec3(81., 46., 1139.),
            dvec3(93., 37., 1124.),
        ];
    }
    let w = [64., 86., 103., 118., 128., 135., 140., 143., 141., 136.][n];
    let post = [38., 51., 65., 74., 83., 90., 96., 98., 96., 91.][n];
    let px = [44., 49., 53., 58., 62., 66., 70., 74., 78., 81.][n];
    let ex = [40., 44., 46., 48., 53., 64., 75., 88., 104., 117.][n];
    let ey = [-60., -76., -88., -94., -99., -102., -100., -92., -78., -56.][n];
    let ez = [
        1405., 1368., 1338., 1305., 1273., 1240., 1210., 1184., 1164., 1149.,
    ][n];
    vec![
        start,
        dvec3((36. - i).max(head + 9.), y + 16., z + 3.),
        dvec3(px, post, z - 1. - i * 0.32),
        if number == 1 {
            dvec3(59., 26., 1434.)
        } else {
            dvec3(px + (w - px) * 0.72, post * 0.78, z - 6. - i * 0.8)
        },
        dvec3(w, 6. + (i - 1.) * 1.45, z - (z - ez) * 0.55),
        dvec3(w - (w - ex) * 0.26, ey * 0.61, z - (z - ez) * 0.86),
        dvec3(ex, ey, ez),
    ]
}

// Sample each Hermite segment independently to preserve the original spacing
// of the articular landmarks, then ease the bends with the endpoints pinned.
fn sample(keys: &[DVec3]) -> Vec<DVec3> {
    let dirs: Vec<_> = keys.windows(2).map(|p| (p[1] - p[0]).normalize()).collect();
    let mut tangents = vec![dirs[0]];
    tangents.extend(dirs.windows(2).map(|pair| (pair[0] + pair[1]).normalize()));
    tangents.push(dirs[dirs.len() - 1]);
    let mut points = Vec::new();
    for (j, p) in keys.windows(2).enumerate() {
        let length = p[0].distance(p[1]);
        let count = (length / 0.93) as usize + 1;
        for k in 0..count {
            let t = k as f64 * (1. / count as f64);
            let blend = 3. * t * t - 2. * t.powi(3);
            points.push(
                p[0] * (1. - blend)
                    + p[1] * blend
                    + length
                        * (tangents[j] * t * (1. - t).powi(2) + tangents[j + 1] * t * t * (t - 1.)),
            );
        }
    }
    points.push(keys[keys.len() - 1]);
    let last = points.len() - 1;
    let mut scratch = points.clone();
    for sigma in [3., 6., 8.] {
        let mut kernel: [f64; 49] =
            std::array::from_fn(|j| (-0.5 * ((j as f64 - 24.) / sigma).powi(2)).exp());
        let total = kernel.iter().sum::<f64>();
        for weight in &mut kernel {
            *weight /= total;
        }
        for (k, p) in points.iter().enumerate() {
            let blurred = kernel
                .iter()
                .enumerate()
                .map(|(j, w)| points[(k + j).saturating_sub(24).min(last)] * *w)
                .sum::<DVec3>();
            let falloff =
                ((k as f64 - 18.) / 22.).clamp(0., 1.) * ((last - k) as f64 / 23.).min(1.);
            scratch[k] = *p + (blurred - *p) * falloff * 0.75;
        }
        std::mem::swap(&mut points, &mut scratch);
    }
    points
}

fn shape(number: usize, u: f64, p: &mut DVec3) {
    let i = number as f64;
    let n = number - 1;
    let amp = (PI * u).sin().powi(2);
    p.z += amp
        * (1.8 * (u * 7. + i * 0.46).sin()
            - [2., 4., 5., 5., 6., 7., 8., 10., 11., 10., 5., 1.][n] * g(u, 0.81, 0.21));
    p.x += amp * (1.5 * (7. * u + i * 0.29).sin() - 0.9 * (12. * u + 0.21 * i).cos());
    p.y += amp * (1.55 * (9. * u + i * 0.64).cos() - 1.9);
    if number > 10 {
        let r = ((u - 0.18) / 0.82).clamp(0., 1.);
        let blend = smooth(r);
        let k = number - 11;
        p.x += blend * [4., -1.][k];
        p.z -= (PI * r).sin() * [6.5, 2.1][k];
        p.y -= blend * [5., 3.][k];
        p.z += (PI * r).sin() * [2.6, 1.4][k];
        p.y -= blend * [3.4, 5.6][k];
        return;
    }
    // Posterior sweep, flare and anterior lift retain separate level profiles.
    let ramp = |a: f64, b: f64| smooth((u - a) / (b - a));
    let base = ramp(0.12, 0.29);
    let swing = g(u, 0.39, 0.166) * base;
    let bow = g(u, 0.66, 0.17) * base;
    let upturn = ramp(0.68, 1.);
    p.z -= swing * [0.5, 1.4, 2.4, 3.8, 5.2, 6.7, 7.8, 8.7, 9.1, 9.3][n];
    p.z -= bow * [1.2, 1.5, 1.6, 2.5, 3.6, 3.9, 4.4, 5.7, 6.6, 6.3][n];
    p.z += upturn * [0.2, -1.6, -2.5, -3.2, -2.4, 1.1, 4., 4.6, 3.3, 1.8][n];
    p.x += base * g(u, 0.58, 0.22) * [-1.1, -1.8, -1.6, -1.2, -0.6, 0.85, 2.6, 4.6, 5.45, 5.8][n];
    p.x += upturn * [-1.2, -1.8, 1.6, 1.9, 2.1, 2.8, 4.4, 5.6, 5.5, 4.6][n];
    p.y -= bow * [0., 1., 1.6, 2.5, 3.7, 4.5, 5.2, 5.2, 4.5, 3.5][n];
    p.y += swing * [-1., -1., -2., -2., -2., -1.5, -1.2, -0.3, 0.7, 1.1][n];
    p.z += ramp(0.87, 1.) * [0., 0.7, 1.2, 1.3, 1.8, 2.4, 3.1, 3.7, 3.9, 3.1][n];
    p.y -= g(u, 0.869, 0.115) * [0., 1., 1., 2.1, 2.9, 3.9, 4.8, 4.8, 4.2, 3.2][n];
    p.x += g(u, 0.81, 0.13) * [0., 0.35, 0.7, 1., 2.1, 2.7, 3.8, 4.6, 4.9, 3.8][n];
}

pub(super) fn build(number: usize) -> Arc {
    let keys = landmarks(number);
    let mut points = sample(&keys);
    let step = 1. / (points.len() - 1) as f64;
    for (j, p) in points.iter_mut().enumerate() {
        shape(number, j as f64 * step, p);
    }
    let mut distances = vec![0.];
    for pair in points.windows(2) {
        distances.push(distances.last().unwrap() + pair[0].distance(pair[1]));
    }
    let neck = keys[0].distance(keys[1]);
    Arc {
        points,
        distances,
        head_z: keys[0].z,
        neck,
        bend: neck + keys[1].distance(keys[2]),
    }
}
