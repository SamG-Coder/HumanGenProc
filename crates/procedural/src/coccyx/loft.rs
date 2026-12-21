//! Five overlapping lofts in the neutral frame, before voxel union.
use super::{ORIGIN_Y, Surface, fade, wave};
use glam::DVec3;
use std::f64::consts::{PI, TAU};

// Arc length, half breadth, ventral and dorsal limits, leftward drift.
const CENTRUM: [[f64; 5]; 34] = [
    [0., 7.75, -4.2, 4.14, 0.],
    [0.23, 8.66, -4.66, 4.53, 0.01],
    [0.69, 9.28, -4.98, 4.82, 0.08],
    [1.37, 9.87, -5.22, 4.92, 0.10],
    [2.52, 10.10, -5.06, 4.72, 0.07],
    [4.8, 9.75, -4.69, 4.23, -0.08],
    [6.84, 8.78, -4.68, 4.16, -0.18],
    [8.7, 7.46, -4.88, 4.38, -0.17],
    [9.84, 6.96, -4.97, 4.35, -0.15],
    [10.64, 6.57, -4.83, 4.01, -0.12],
    [11.12, 6.05, -4.20, 3.77, -0.10],
    [11.55, 6.05, -4.11, 3.64, -0.10],
    [12.03, 6.50, -4.45, 3.88, -0.08],
    [12.93, 6.85, -4.55, 4.07, -0.02],
    [14.66, 6.76, -4.34, 4.08, 0.08],
    [16.95, 6.38, -3.95, 3.68, 0.12],
    [18.79, 6.02, -4.06, 3.82, 0.11],
    [19.59, 5.74, -4.1, 3.68, 0.14],
    [20.40, 5.20, -3.44, 3.23, 0.19],
    [20.90, 5.27, -3.61, 3.37, 0.22],
    [21.86, 5.68, -3.81, 3.52, 0.28],
    [23.14, 5.65, -3.54, 3.58, 0.35],
    [25.31, 5.05, -3.13, 3.23, 0.34],
    [26.78, 4.64, -3.21, 3.28, 0.31],
    [27.56, 4.19, -3.17, 3.17, 0.27],
    [28.12, 3.67, -2.80, 2.82, 0.22],
    [28.80, 3.74, -2.92, 2.92, 0.19],
    [29.9, 3.87, -3.06, 2.99, 0.13],
    [31.25, 3.43, -2.70, 2.70, 0.08],
    [32.53, 2.74, -2.19, 2.11, 0.05],
    [33.47, 2.18, -1.86, 1.82, 0.01],
    [34.10, 1.76, -1.48, 1.40, -0.05],
    [34.55, 0.99, -0.84, 0.76, -0.09],
    [34.76, 0.27, -0.26, 0.21, -0.11],
];
const CORNU: [[f64; 5]; 12] = [
    [-9.28, 0.54, 1.15, 2.03, 5.18],
    [-8.36, 1.72, 0.85, 3.98, 5.80],
    [-7.27, 2.86, 0.48, 5.36, 6.07],
    [-5.63, 3.41, 0.95, 6.67, 6.64],
    [-4.09, 3.16, 1.99, 7.97, 7.46],
    [-2.64, 2.52, 3.94, 8.90, 8.01],
    [-1.28, 2.04, 5.97, 9.71, 8.30],
    [-0.37, 1.79, 6.75, 10.18, 8.29],
    [0.30, 1.82, 7.02, 10.17, 8.24],
    [0.75, 1.74, 7.26, 10.12, 8.18],
    [1.0, 1.37, 7.69, 9.87, 8.16],
    [1.08, 0.84, 8.07, 9.42, 8.17],
];
const PROCESS: [[f64; 5]; 11] = [
    [5.6, 1.18, -0.05, 2.71, -6.70],
    [7.25, 3.73, -1.38, 4.65, -5.66],
    [8.92, 3.45, -1.84, 4.94, -4.91],
    [10.6, 2.79, -1.69, 4.37, -4.37],
    [12.45, 2.22, -1.42, 3.66, -3.93],
    [13.97, 2.01, -1.28, 3.45, -3.79],
    [15.18, 2.17, -1.54, 3.20, -3.83],
    [15.94, 2.14, -1.69, 3.00, -3.72],
    [16.52, 1.78, -1.45, 2.56, -3.58],
    [16.96, 1.18, -0.81, 2.03, -3.46],
    [17.2, 0.36, 0.15, 1.22, -3.35],
];

// Close the oriented boundary with the discrete harmonic extension
// onto a square. Successive over-relaxation uses the optimal spectral
// parameter for this square Laplacian. Displace only after solving.
fn cap(points: &mut Vec<DVec3>, faces: &mut Vec<[usize; 4]>, n: usize, base: usize, reverse: bool) {
    let m = n / 4;
    let stride = m + 1;
    let mut grid = vec![0; stride * stride];
    for i in 0..n {
        let (r, c) = match i / m {
            0 => (0, i),
            1 => (i - m, m),
            2 => (m, 3 * m - i),
            _ => (n - i, 0),
        };
        grid[r * stride + c] = base + if reverse { n - 1 - i } else { i };
    }
    for r in 1..m {
        for c in 1..m {
            grid[r * stride + c] = points.len();
            points.push(DVec3::ZERO);
        }
    }
    let weight = 2. / (1. + (PI / m as f64).sin());
    for _ in 0..9 * m {
        for r in 1..m {
            for c in 1..m {
                let i = r * stride + c;
                let mean = (points[grid[i - stride]]
                    + points[grid[i + stride]]
                    + points[grid[i - 1]]
                    + points[grid[i + 1]])
                    * 0.25;
                let p = &mut points[grid[i]];
                *p += (mean - *p) * weight;
            }
        }
    }
    for r in 0..m {
        for c in 0..m {
            let i = r * stride + c;
            faces.push([grid[i], grid[i + 1], grid[i + 1 + stride], grid[i + stride]]);
        }
    }
}

// Interpolate centre and half depth independently before evaluating each
// superellipse. Preserve the loop order through the two reflected lofts.
fn append<const N: usize>(
    mesh: &mut Surface,
    stations: [[f64; 5]; N],
    n: usize,
    steps: usize,
    power: f64,
    mirror: bool,
    sculpt: impl Fn([f64; 3]) -> [f64; 3],
) {
    let controls = stations.map(|[z, r, lo, hi, x]| [z, r, (lo + hi) * 0.5, (hi - lo) * 0.5, x]);
    let rows = (N - 1) * steps;
    let ring: Vec<_> = (0..n)
        .map(|j| {
            let (s, c) = (j as f64 * TAU / n as f64).sin_cos();
            let scale = (s.abs().powf(power) + c.abs().powf(power)).powf(-1. / power);
            (s * scale, -c * scale)
        })
        .collect();
    let mut points = Vec::with_capacity((rows + 1) * n + 2 * (n / 4 - 1).pow(2));
    let mut faces = Vec::with_capacity(points.capacity());
    for i in 0..=rows {
        let [z, rx, y, ry, x] = crate::clavicle::loft(&controls, i, steps);
        for (j, &(u, v)) in ring.iter().enumerate() {
            points.push(DVec3::new(x + u * rx, y + v * ry, z));
            if i < rows {
                let a = i * n + j;
                let b = i * n + (j + 1) % n;
                faces.push([a, b, b + n, a + n]);
            }
        }
    }
    cap(&mut points, &mut faces, n, 0, true);
    cap(&mut points, &mut faces, n, rows * n, false);
    let base = mesh.vertices.len() as u32;
    mesh.vertices.extend(
        points
            .into_iter()
            .map(|p| sculpt(p.to_array()).map(|v| v as f32)),
    );
    for mut face in faces {
        if mirror {
            face.reverse();
        }
        let [a, b, c, d] = face.map(|i| base + i as u32);
        mesh.triangles.extend([[a, b, c], [a, c, d]]);
    }
}

fn centrum([x, y, z]: [f64; 3]) -> [f64; 3] {
    let s = -z;
    let mut p = DVec3::new(x, y, z);
    // Shallow cup at the S5 plate and the channel between the cornua.
    let rim = (x / 8.4).hypot(y / 4.48);
    p.z += (0.39 * wave(rim - 0.87, 0.14) - 0.16 * wave(rim, 0.61)
        + 0.073 * (0.68 * x - 0.46 * y).sin()
        + 0.038 * (1.1 * x + 0.72 * y).cos())
        * wave(s, 1.42);
    p.y -= 0.77 * wave(x, 4.1) * wave(s - 5., 3.45) * fade(y / 3.6);
    p.y += 0.44 * wave(x, 4.6) * wave(s - 5.4, 2.6) * fade(-y / 3.7);
    p.y += (80.6 - ORIGIN_Y - 0.11 * y) * wave(s, 5.96);
    p.x -= 0.36 * wave(s - 6.4, 3.26) * (x / 3.).tanh();

    // Paired transverse remnants and tubercles on Co2 through Co4.
    for side in [-1., 1.] {
        for (level, xc, width, heave, tub, tw, shift) in [
            (13.86, 4.89, 2.08, 1.38, 2.09, 1.39, 0.34),
            (22.74, 3.83, 1.96, 0.90, 1.46, 1.21, -0.24),
            (30.11, 2.48, 1.56, 0.56, 0.86, 0.98, 0.13),
        ] {
            let dx = side * x - xc;
            let h = s - level + shift * side;
            p.x += side
                * (heave + 0.17 * side)
                * fade((dx + 1.04) / 2.36)
                * wave(h + 0.14 * y, width)
                * wave(y - 0.40, 3.13);
            p.y += (tub - 0.17 * side)
                * wave(dx + 0.29 * h, tw)
                * wave(h + 0.62, 2.05)
                * fade(y / 2.38);
            p.y -= 0.24 * wave(dx + 1.5, 1.3) * wave(h - 0.08, 1.83) * fade(-y / 2.38);
        }
    }
    for (level, width, amp) in [(11.35, 5.9, 0.44), (20.43, 4.95, 0.32), (28.08, 3.7, 0.28)] {
        p.z += wave(s - level, 2.66)
            * (amp * ((x / width).powi(2) - 0.3)
                + 0.16 * (x * 0.86 + 0.13 * level).sin()
                + 0.08 * y
                + 0.22 * x / width);
    }
    p.to_array()
}

pub(super) fn build() -> Surface {
    let mut mesh = Surface {
        vertices: Vec::new(),
        triangles: Vec::new(),
    };
    let mut stations = CENTRUM;
    stations.reverse();
    for s in &mut stations {
        s[0] = -s[0];
    }
    append(&mut mesh, stations, 128, 6, 2.34, false, centrum);
    for side in [-1., 1.] {
        append(
            &mut mesh,
            CORNU,
            64,
            5,
            2.14,
            side < 0.,
            |[x, mut y, mut z]| {
                y -= 0.18 * side * fade((z + 5.) / 4.7) + 0.65 * wave(z + 5., 2.7);
                z += (0.07 * side + 0.09 * (x - 8.) - 0.06 * (y - 8.7)) * fade((z + 2.) / 3.);
                [side * (x - 0.38 * wave(z + 0.93, 1.26)), y, z]
            },
        );
        // The transverse processes use X as the loft axis.
        append(
            &mut mesh,
            PROCESS,
            64,
            5,
            2.65,
            side > 0.,
            |[mut z, mut y, x]| {
                let outer = fade((x - 8.) / 9.);
                z += 0.16 * (y - 1.6) * outer + side * 0.57 * outer + 0.26 * wave(x - 12., 2.77);
                z -= (0.76 - 0.23 * side) * fade((x - 12.5) / 4.8);
                y += (0.35 * side - 0.25 * (z + 4.0)) * outer - 1.18 * wave(x - 8.8, 5.87);
                [side * x + 0.32 * outer, y, z]
            },
        );
    }
    mesh
}
