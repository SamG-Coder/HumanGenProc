//! Carpal construction from PSN511/model/hands.py. Each landmark station
//! specifies centre x, centre y, elevation z and the two radii in mm.
//! A harmonic cap closes each end station.
use super::{Mesh, Surface, g};
use glam::DVec3;
use std::f64::consts::TAU;

const SEG: usize = 72;
const STEPS: usize = 10;
type Station = [f64; 5];

// Shape-preserving cubic Hermite interpolation. On a nonuniform axis
// the two secants are weighted by the opposing interval lengths.
fn slope(stations: &[Station], i: usize, k: usize) -> f64 {
    let interval = |j: usize| {
        let a = stations[j];
        let b = stations[j + 1];
        let h = b[2] - a[2];
        (h, (b[k] - a[k]) / h)
    };
    if i == 0 {
        return interval(i).1;
    }
    let (h0, d0) = interval(i - 1);
    if i + 1 == stations.len() {
        return d0;
    }
    let (h1, d1) = interval(i);
    if d0 * d1 <= 0. {
        return 0.;
    }
    let a = 2. * h1 + h0;
    let b = h1 + 2. * h0;
    (a + b) / (a / d0 + b / d1)
}

fn loft(rows: &[Station], power: f64) -> Mesh {
    let stations: Vec<_> = rows
        .iter()
        .rev()
        .map(|&[x, y, z, w, h]| {
            [
                x,
                y,
                z,
                if w == 0. { 1.65 } else { w },
                if h == 0. { 1.85 } else { h },
            ]
        })
        .collect();
    let count = (stations.len() - 1) * STEPS + 1;
    let mut mesh = Mesh::default();
    let exponent = 2.14 / power;
    let section: [(f64, f64); SEG] = std::array::from_fn(|j| {
        let (x, y) = (j as f64 * TAU / SEG as f64).sin_cos();
        let r = (x.abs().powf(exponent) + y.abs().powf(exponent)).powf(-1. / exponent);
        (x * r, -y * r)
    });
    for row in 0..count {
        let i = (row / STEPS).min(stations.len() - 2);
        let t = (row - i * STEPS) as f64 / STEPS as f64;
        let a = stations[i];
        let b = stations[i + 1];
        let [x, y, z, w, h]: Station = std::array::from_fn(|k| {
            let d = (1. - t) * slope(&stations, i, k) - t * slope(&stations, i + 1, k);
            a[k] + (b[k] - a[k]) * t * t * (3. - 2. * t) + (b[2] - a[2]) * t * (1. - t) * d
        });
        mesh.points.extend(
            section
                .iter()
                .map(|&(u, v)| DVec3::new(x + u * w, y + v * h, z)),
        );
        if row > 0 {
            for j in 0..SEG {
                let a = (row - 1) * SEG + j;
                let b = (row - 1) * SEG + (j + 1) % SEG;
                mesh.faces.push([a, b, b + SEG, a + SEG]);
            }
        }
    }
    cap(&mut mesh, 0, true);
    cap(&mut mesh, (count - 1) * SEG, false);
    mesh
}

// Fill each 72-point rim by a discrete harmonic patch. Relax the two
// interior coordinates while the rim and the plane remain fixed.
fn cap(mesh: &mut Mesh, start: usize, reverse: bool) {
    const N: usize = SEG / 4;
    const W: usize = N + 1;
    let mut ids = [0; W * W];
    for j in 0..N {
        for (side, slot) in [j, j * W + N, N * W + N - j, (N - j) * W]
            .into_iter()
            .enumerate()
        {
            let index = side * N + j;
            ids[slot] = start + if reverse { SEG - 1 - index } else { index };
        }
    }
    let centre = mesh.points[start..start + SEG].iter().sum::<DVec3>() / SEG as f64;
    for r in 1..N {
        for c in 1..N {
            ids[r * W + c] = mesh.points.len();
            mesh.points.push(centre);
        }
    }
    // Successive over-relaxation for this fixed square grid. The error
    // after 100 sweeps is far below the eventual float32 precision.
    let omega = 2. / (1. + (std::f64::consts::PI / N as f64).sin());
    for _ in 0..100 {
        for r in 1..N {
            for c in 1..N {
                let i = r * W + c;
                let p = |j: usize| mesh.points[ids[j]];
                let average = (p(i - 1) + p(i + 1) + p(i - W) + p(i + W)) * 0.25;
                mesh.points[ids[i]] = p(i).lerp(average, omega);
            }
        }
    }
    for r in 0..N {
        for c in 0..N {
            let i = r * W + c;
            mesh.faces
                .push([ids[i], ids[i + 1], ids[i + 1 + W], ids[i + W]]);
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Carpal {
    Scaphoid,
    Lunate,
    Triquetrum,
    Pisiform,
    Trapezium,
    Trapezoid,
    Capitate,
    Hamate,
}
use Carpal::*;
impl Carpal {
    fn sculpt(self, point: DVec3, centre: f64, extent: f64) -> DVec3 {
        let [a, b, c] = point.to_array();
        let (mut x, mut y, mut z) = (a, b, c);
        match self {
            Scaphoid => {
                x += 0.11 * (y + 10.) - 4.95 * g(z - 832., 3.5) * ((263. - x) / 6.6).max(0.);
                y -= 4.6 * g(z - 830.7, 3.85) * g(x - 266., 3.3) * g(y + 22., 5.7);
                x += 1.1 * g(z - 838., 3.) * g(x - 253., 4.);
                z += 0.14 * (y + 13.) * g(z - 827., 3.) - 0.34 * g(x - 257., 3.) * g(z - 845., 3.);
                y += 0.86 * g(x - 260., 2.2) * g(z - 839., 4.) * g(y + 19., 5.);
            }
            Lunate => {
                z += 1.74 * g(z - 836., 3.) * g(y + 10., 5.)
                    - 1.17 * g(z - 837., 3.) * g(y + 17., 3.);
                x += 0.078 * (y + 10.);
                y += 0.49 * g(x - 243., 2.8) * g(y + 20., 4.);
            }
            Triquetrum => {
                x += 0.17 * (y + 9.) - 0.083 * (z - 838.);
                z += 0.19 * (x - 228.) * g(z - 842., 6.);
                y += 0.47 * g(y + 17., 4.) * g(x - 225., 3.);
                x -= 1.12 * g(y + 7., 3.) * g(z - 834., 3.);
            }
            Pisiform => {
                z += 0.22 * (x - 225.);
                x += 0.10 * (y + 23.) + 0.50 * g(z - 835., 2.6);
                y -= 0.58 * g(z - 838., 2.3) * g(y + 28., 3.);
            }
            Trapezium => {
                z += 0.046 * (x - 271.).powi(2) * g(z - 810., 3.1)
                    - 0.021 * (y + 16.).powi(2) * g(z - 810., 2.7);
                y -= 4.0 * g(x - 274., 2.2) * g(z - 816., 5.) * g(y + 24., 4.5);
                y += 1.4 * g(x - 270., 1.5) * g(z - 817., 4.3) * g(y + 24., 4.5);
                x += 0.6 * g(z - 820., 3.) * g(y + 16., 5.);
            }
            Trapezoid => {
                x += 0.23 + 0.045 * (y + 9.) + 0.5 * g(z - 816., 2.8) * g(y + 15., 4.);
                z -= 0.16 * (y + 9.) * g(z - 826., 5.);
                y += 0.93 * g(x - 256., 2.4) * g(y + 17., 3.);
            }
            Capitate => {
                x += 0.8 * g(z - 830., 3.9) * g(x - 250., 4.);
                y += 1.1 * g(z - 822., 2.3) * g(y + 17., 5.);
                y -= 0.77 * g(x - 244., 1.5) * g(z - 816., 3.6) * g(y + 18., 3.);
                z -= 0.031 * (x - 244.).powi(2) * g(z - 811., 2.7);
                x += 0.22 * g(x - 238., 2.8);
                x -= 0.47 * g(x - 238., 2.2) * g(z - 830., 2.4);
            }
            Hamate => {
                let r = g(x - 229., 3.68) * g(z - 820., 4.6) * g(y + 19., 5.3);
                y -= 11.45 * r;
                x += 5.85 * g(y + 30., 5.1);
                z -= 2.30 * g(y + 30., 4.8);
                z += 0.52 * g(x - 228., 1.6) * g(z - 811., 2.4);
            }
        }
        // The surface relief and joint recesses are evaluated in the unsmoothed
        // loft frame, independently of the main anatomical warp.
        let relief = 0.115 * (a * 0.87 + b * 0.6 + c * 0.23).sin() * (b * 0.74 - c * 0.91).cos()
            + 0.065 * (c * 1.9 - a * 1.31 + b).sin();
        let k = g((b - centre).abs() - extent, 3.25);
        y += k * (1.9 * relief + 0.40 * (0.44 * a - 0.22 * b).sin() * (0.66 * c + 0.21 * b).cos());
        let pit = |xc, yc, zc, w, h, d| g(a - xc, w) * g(b - yc, h) * g(c - zc, d);
        match self {
            Pisiform => {
                y -= 0.71;
                y += 1.56 * pit(225., -17., 837., 4., 2.9, 4.)
                    - 0.94 * pit(223., -27., 834., 2.4, 3., 2.);
                z += 0.7 * pit(226., -23., 843., 2.4, 3., 3.);
            }
            Lunate => {
                z -= 1.85 * pit(244., -17., 837., 6., 3.5, 4.)
                    + 1.8 * pit(244., -3., 837., 6., 3., 4.);
                y += 1.35 * pit(242., -19., 842., 3., 4., 2.);
            }
            Scaphoid => {
                x += 1.24 * pit(254., -9., 839., 3., 6., 3.8);
                y += 1.44 * pit(259., -19., 842., 2.7, 5., 2.2);
                y -= 1.10 * pit(263., -4., 833., 3., 4., 2.);
            }
            Triquetrum => {
                y += 1.7 * pit(226., -1., 836., 3.2, 4., 3.6);
                z += 1.1 * pit(230., -9., 830., 4., 3.1, 3.);
            }
            Capitate => {
                y += 1.24 * pit(245., -18., 816., 1.8, 3., 2.);
                y -= 1.66 * pit(244., -2., 824., 5., 3., 1.8);
                z += 1.15 * pit(244., -10., 810., 3.7, 6.2, 2.4);
            }
            Hamate => {
                z += 1.19 * pit(232., -10., 810., 3.1, 5., 3.)
                    + 0.84 * pit(224., -10., 810., 3., 5., 3.);
                y -= 1.18 * pit(230., -3., 820., 3., 3., 3.);
            }
            Trapezoid => {
                y -= 1.47 * pit(256., -1., 821., 2.1, 4., 3.);
                z += 0.83 * pit(256., -9., 812., 2.7, 5., 3.);
            }
            Trapezium => {
                y += 0.94 * pit(270., -24., 815., 3., 4., 4.);
                z -= 1.15 * pit(269., -16., 823., 4., 5., 3.);
            }
        }
        DVec3::new(x, y, z)
    }
}

pub(super) fn generate(out: &mut Vec<(String, Surface)>) {
    for &(bone, rows, power) in PROFILES {
        let mut mesh = loft(rows, power);
        let centre = rows[rows.len() / 2][1];
        let extent = rows.iter().map(|s| s[4]).fold(0., f64::max);
        for p in &mut mesh.points {
            *p = bone.sculpt(*p, centre, extent);
        }
        // Only these two carpi need distinct left and right wrist seating.
        let raised = match bone {
            Scaphoid => Some((false, 1.35)),
            Lunate => Some((true, 3.35)),
            _ => None,
        };
        if let Some((left, rise)) = raised {
            let mut separate = Mesh {
                points: mesh.points.clone(),
                faces: mesh.faces.clone(),
            };
            for p in &mut separate.points {
                p.z += 1.65 + rise * g(p.z - 849., 6.8);
            }
            separate.smooth();
            let side = if left { "left" } else { "right" };
            out.push((format!("{bone:?} - {side}"), separate.surface(left)));
        }
        for p in &mut mesh.points {
            p.z += 1.65;
        }
        mesh.smooth();
        for (side, left) in [("left", true), ("right", false)] {
            if raised.is_some_and(|(which, _)| which == left) {
                continue;
            }
            out.push((format!("{bone:?} - {side}"), mesh.surface(left)));
        }
    }
}

const PROFILES: &[(Carpal, &[Station], f64)] = &[
    (
        Scaphoid,
        &[
            [258., -10., 849., 0., 0.],
            [259., -10., 847., 5., 6.],
            [259., -10., 844., 7.2, 9.],
            [260., -11., 839., 7.6, 9.4],
            [262., -12., 835., 6., 7.8],
            [265., -14., 830., 7., 8.],
            [266., -15., 827., 5.4, 6.],
            [266., -15., 826., 0., 0.],
        ],
        0.91,
    ),
    (
        Lunate,
        &[
            [243., -9., 849., 0., 0.],
            [243., -9., 847., 5., 7.],
            [243., -9., 844., 7.1, 10.],
            [243., -10., 839., 7.8, 10.],
            [243., -10., 837., 6.6, 9.],
            [243., -10., 836., 0., 0.],
        ],
        0.8,
    ),
    (
        Triquetrum,
        &[
            [228., -9., 846., 0., 0.],
            [228., -9., 843., 5., 6.],
            [227., -9., 838., 7.2, 8.],
            [228., -9., 833., 8., 7.],
            [229., -10., 830., 5.7, 5.],
            [229., -10., 829., 0., 0.],
        ],
        0.87,
    ),
    (
        Pisiform,
        &[
            [225., -23., 844., 0., 0.],
            [225., -23., 842., 4., 4.],
            [225., -23., 837., 5.4, 5.],
            [225., -23., 832., 4., 4.],
            [225., -23., 830., 0., 0.],
        ],
        1.,
    ),
    (
        Trapezium,
        &[
            [269., -16., 824., 0., 0.],
            [269., -16., 823., 5., 6.],
            [270., -16., 819., 7.7, 9.],
            [271., -16., 814., 8.3, 9.],
            [271., -16., 810., 7., 7.],
            [271., -16., 809., 0., 0.],
        ],
        0.72,
    ),
    (
        Trapezoid,
        &[
            [256., -9., 828., 0., 0.],
            [256., -9., 825., 4.5, 6.],
            [256., -9., 820., 5., 8.],
            [256., -9., 815., 5.7, 8.],
            [256., -9., 812., 5., 6.],
            [256., -9., 811., 0., 0.],
        ],
        0.63,
    ),
    (
        Capitate,
        &[
            [244., -10., 835., 0., 0.],
            [244., -10., 833., 4.3, 5.4],
            [244., -10., 829., 6.3, 8.4],
            [244., -10., 824., 5.7, 8.],
            [244., -10., 819., 5.3, 7.5],
            [244., -10., 814., 6., 8.9],
            [244., -10., 811., 5.8, 8.],
            [244., -10., 810., 0., 0.],
        ],
        0.78,
    ),
    (
        Hamate,
        &[
            [231., -11., 828., 0., 0.],
            [232., -11., 825., 4., 6.],
            [230., -11., 821., 7., 7.8],
            [229., -11., 816., 8.3, 8.4],
            [229., -11., 812., 8.8, 8.7],
            [229., -11., 811., 7.9, 8.],
            [229., -11., 810., 0., 0.],
        ],
        0.77,
    ),
];
