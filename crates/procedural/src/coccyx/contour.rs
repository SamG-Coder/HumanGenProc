//! Surface relief and bending in the sagittal plane.
use super::{ORIGIN_Y, ORIGIN_Z, fade, wave};
use crate::{sampling::Rng, voxel};
use glam::{DVec2, DVec3};

// Angle of inclination in degrees at each arc distance in millimetres.
const BENDS: [[f64; 2]; 10] = [
    [-2., -3.1],
    [0., 0.],
    [5., 6.1],
    [9.3, 10.5],
    [13.6, 24.3],
    [18.7, 28.3],
    [22.7, 39.8],
    [26.8, 43.9],
    [30.4, 51.7],
    [35., 54.2],
];

fn inclination(s: f64) -> f64 {
    let i = BENDS
        .partition_point(|p| p[0] <= s)
        .saturating_sub(1)
        .min(BENDS.len() - 2);
    let step = |j: usize| BENDS[j + 1][0] - BENDS[j][0];
    let secant = |j: usize| (BENDS[j + 1][1] - BENDS[j][1]) / step(j);
    let slope = |j: usize| {
        if j == 0 || j == BENDS.len() - 1 {
            return secant(j.min(BENDS.len() - 2));
        }
        let (a, b) = (2. * step(j) + step(j - 1), step(j) + 2. * step(j - 1));
        (a + b) / (a / secant(j - 1) + b / secant(j))
    };
    let t = ((s - BENDS[i][0]) / step(i)).clamp(0., 1.);
    (BENDS[i][1]
        + (BENDS[i + 1][1] - BENDS[i][1]) * fade(t)
        + step(i) * t * (1. - t) * ((1. - t) * slope(i) - t * slope(i + 1)))
    .to_radians()
}

// Integrate the tangent at 0.01 mm intervals and retain the angle for
// rotating each section around the interpolated centreline.
fn arc() -> Vec<DVec3> {
    let mut path = Vec::with_capacity(3801);
    let mut p = DVec2::ZERO;
    let mut prev = DVec2::ZERO;
    for i in 0..=3800 {
        let angle = inclination(f64::from(i) * 0.01 - 2.);
        let tangent = DVec2::new(angle.sin(), angle.cos());
        if i > 0 {
            p += 0.005 * (prev + tangent);
        }
        path.push(DVec3::new(angle, p.x, p.y));
        prev = tangent;
    }
    let origin = path[200];
    for p in &mut path {
        p.y = ORIGIN_Y - (p.y - origin.y);
        p.z = ORIGIN_Z - (p.z - origin.z);
    }
    path
}

// The original NumPy recipe draws the entire array of normal samples
// before drawing any frequencies or phases.
fn grain() -> [(DVec3, f64); 21] {
    let mut rng = Rng::seed(511);
    let mut waves: [DVec3; 21] =
        std::array::from_fn(|_| DVec3::new(rng.normal(), rng.normal(), rng.normal()));
    for freq in &mut waves {
        *freq *= (1.25 + (4.8 - 1.25) * rng.random()) / freq.length();
    }
    // The phase range in model/coccyx.py ends just short of one turn.
    #[allow(clippy::approx_constant)]
    waves.map(|v| (v, rng.random() * 6.283))
}

fn relief([x, y, s]: [f64; 3], waves: &[(DVec3, f64)]) -> f64 {
    let back = fade((y - 0.65) / 2.35);
    let vent = fade((-y - 0.50) / 2.66);
    let mut r = 0.105 * (0.79 * x - 0.48 * s + 0.37 * y).sin() * (0.83 * y + 0.77 * s).cos()
        + 0.095 * (0.97 * s + 0.41 * x).sin() * (1.11 * x - 0.14 * y).cos()
        + 0.048 * (1.93 * x + 0.52 * s + 1.02 * y).cos() * (1.32 * y - 0.81 * s).sin();
    r *= 0.79 + 0.21 * back;
    r -= back
        * (0.25 * wave(x, 3.0) * wave(s - 13.3, 4.4)
            + 0.2 * wave(x - 0.2, 1.35) * wave(s - 23.1, 3.3));
    // The narrow ridges below the plate converge toward the tip.
    for side in [-1., 1.] {
        let dx = side * x - (6.22 - 0.145 * s);
        r += back
            * wave(s - 17.46, 10.25)
            * (0.38 * wave(dx - 0.5, 1.14) - 0.29 * wave(dx + 1., 0.91));
        r += back
            * wave(s - 6.8, 4.53)
            * (0.33 * wave(dx + 0.3 * s - 3.3, 1.1) - 0.23 * wave(dx + 0.21 * s - 0.89, 1.12));
        r += vent
            * wave(s - 6.36, 3.16)
            * (0.36 * wave(dx - 1., 1.21) - 0.31 * wave(dx + 0.47, 1.58));
        r += vent
            * wave(s - 5.39, 2.51)
            * (0.14 * wave(dx + 3.1, 0.67) - 0.11 * wave(dx + 4.21, 0.77));
        r += vent
            * wave(s - 15.37, 2.63)
            * (0.21 * wave(dx - 0.31, 0.94) - 0.26 * wave(dx + 1.28, 1.1));
        r += vent
            * wave(s - 24.36, 2.24)
            * (0.17 * wave(dx - 0.59, 1.) - 0.2 * wave(dx + 1.12, 0.86));
        // Lateral insertions and shoulders of the transverse processes.
        r += wave(s - 4.0, 2.85)
            * wave(side * x - 14.61, 3.8)
            * (0.15 * (1.45 * y - 0.65 * x).cos() + 0.09 * (2.61 * s + 0.51 * x).sin());
        r += wave(s - 6.2, 2.63)
            * wave(side * x - 10.6, 2.73)
            * (0.21 * wave(y + 0.95, 0.87) - 0.24 * wave(y - 1.5, 1.04));
        r += wave(s - 5.03, 1.68)
            * wave(side * x - 13.41, 2.76)
            * (0.065 * (1.8 * y - 0.77 * x).cos() + 0.05 * (3.62 * s + 0.66 * x).sin());
    }
    r += 0.13 * wave(x, 2.71) * wave(s - 29.56, 2.52) * (back - 0.42 * vent);
    let grain = waves
        .iter()
        .map(|(f, t)| (f.x * x + f.y * y + f.z * s + t).sin())
        .sum::<f64>();
    r += grain * (0.016 + 0.005 * back + 0.005 * fade((x.abs() - 6.) / 6.));
    r += vent
        * wave(x, 7.7)
        * wave(s - 5.94, 3.82)
        * (0.085 * (3.2 * x + 0.41 * s).sin()
            + 0.105 * (1.72 * x - 0.23 * s).cos()
            + 0.054 * (4.23 * x + 0.64 * s).cos());
    r += back
        * wave(s - 16.3, 11.47)
        * wave(x, 5.8)
        * (0.078 * (2.72 * x + 0.47 * s).sin() + 0.098 * (1.44 * x - 0.23 * s).cos());
    r * fade((s - 0.4) / 2.2) * fade((34.6 - s) / 3.3)
}

// Diffuse displacement directions across the quad edges. Retain the
// magnitude loss to suppress relief in the tight corners of the union.
fn directions(vertices: &[[f32; 3]], quads: &[[u32; 4]], edges: &[[u32; 2]]) -> Vec<DVec3> {
    let mut directions: Vec<_> = voxel::normals(vertices, quads.iter().map(|f| &f[..]))
        .into_iter()
        .map(|n| n.as_dvec3())
        .collect();
    let mut count = vec![0u32; vertices.len()];
    let mut sums = vec![DVec3::ZERO; vertices.len()];
    for &index in edges.as_flattened() {
        count[index as usize] += 1;
    }
    for _ in 0..28 {
        sums.fill(DVec3::ZERO);
        for &[a, b] in edges {
            sums[a as usize] += directions[b as usize];
        }
        for &[a, b] in edges {
            sums[b as usize] += directions[a as usize];
        }
        for ((n, total), &degree) in directions.iter_mut().zip(&sums).zip(&count) {
            *n = *total / f64::from(degree);
        }
    }
    for n in &mut directions {
        *n *= n.length_squared();
    }
    directions
}

pub(super) fn apply(vertices: &mut [[f32; 3]], quads: &[[u32; 4]], edges: &[[u32; 2]]) {
    let normals = directions(vertices, quads, edges);
    let waves = grain();
    let path = arc();
    for (p, n) in vertices.iter_mut().zip(normals) {
        let [x, y, z] = p.map(f64::from);
        let s = -z;
        let mut displaced = DVec3::new(x, y, z);
        displaced.x +=
            0.18 * (0.32 * s + 0.17 * y).sin() * fade(s / 3.) - 0.24 * fade((s - 18.8) / 14.);
        displaced.z += 0.19 * wave(s - 6., 3.97) * (0.53 * x - 0.11 * y).sin();
        displaced += n * relief([x, y, s], &waves);
        let t = ((2. - displaced.z) * 100.).clamp(0., 3800.);
        let i = (t as usize).min(path.len() - 2);
        let [theta, cy, cz] = path[i].lerp(path[i + 1], t - i as f64).to_array();
        *p = [
            displaced.x,
            cy + displaced.y * theta.cos(),
            cz - displaced.y * theta.sin(),
        ]
        .map(|v| v as f32);
    }
}
