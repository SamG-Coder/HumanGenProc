//! PSN511/model/LT.py. The loft has a linear profile with a deformed rim
//! at each end. Two smoothing passes operate on the edges of the quad mesh.

use super::{Surface, g, section, standing, stations, triangles};
use glam::Vec3;
use std::f64::consts::{FRAC_PI_2, TAU};

pub(super) const N: usize = 144;
const DISTAL_CAP: usize = 31;
const PROXIMAL_CAP: usize = 36;
const LAST_SHAFT_RING: usize = DISTAL_CAP + (34 + 115 + 112) - 1;

fn outline([z, _, _, width, depth, a]: [f64; 6], t: f64) -> [f64; 2] {
    let (s, c) = t.sin_cos();
    let angular = |center: f64, span| g(2. * ((t - center) * 0.5).sin(), span);
    let h = |center, span| g(z - center, span);

    // Rotating triangular shaft, anterior crest and interosseous ridge.
    let phi = -FRAC_PI_2 + 0.20 * ((z - 210.) / 56.).sin() - 0.10;
    let mut f = 1. + a * (0.122 * (3. * (t - phi)).cos() + 0.025 * (6. * (t - phi)).cos() - 0.048);
    f += a * (0.055 * angular(phi, 0.13) + 0.055 * angular(phi + TAU / 3., 0.16));
    let mut x = 0.5 * width * c * f;
    let mut y = 0.5 * depth * s * f;
    y -= a
        * (1.12 * angular(phi, 0.118) + 0.6 * angular(phi, 0.27)
            - 0.87 * angular(phi + 0.44, 0.26));
    x += a
        * (0.95 * angular(phi + 2.02, 0.114)
            - 0.65 * angular(phi + 1.5, 0.33)
            - 0.55 * angular(phi + 2.31, 0.24));
    y += a * (0.76 * angular(1.33 + 0.15 * (z / 45.).sin(), 0.12) - 0.4 * angular(1.89, 0.32));

    // Anterior tuberosity, Gerdy's tubercle and the two condylar lobes.
    y -= 8.7 * angular(-1.48, 0.325) * h(412., 15.) + 2. * angular(-1.57, 0.21) * h(388., 20.);
    y -= 3.3 * angular(-0.82, 0.26) * h(435., 7.);
    let proximal = h(451., 23.);
    y *= 1.
        + proximal * (0.175 * g(x + 18., 12.) + 0.065 * g(x - 20., 10.) - 0.045 * (x / 8.).tanh());
    y -= proximal * angular(FRAC_PI_2, 0.25) * 7.;
    y += proximal * angular(-FRAC_PI_2, 0.21) * 2.;

    // Soleal line and nutrient depression behind the knee, fibular notch
    // and medial tendon sulci at the ankle.
    y += angular(FRAC_PI_2, 1.2)
        * (1.8 * g(z - 379. - 1.6 * x, 6.)
            - 1.5 * h(404., 16.)
            - 1.1 * h(347., 4.) * g(x - 4., 2.));
    x -= angular(0.43, 0.46) * h(429., 10.) * 5.5;
    x -= angular(0.05, 0.41) * h(87., 19.) * 4.1;
    x += angular(2.73, 0.19) * h(86., 21.) * 1.7;
    y -= angular(1.95, 0.13) * h(89., 21.) * 1.2;
    y += 0.11 * x * h(78., 44.);

    // Relief around the condylar rim and tibial tubercle.
    let inset = 0.88 * h(446., 2.8) - 1.14 * h(439., 4.);
    y += inset * s;
    x += inset * c * (1. - angular(0.45, 0.62));
    y -= 1.7 * angular(-1.9, 0.44) * h(431., 9.);
    y += 2.0 * angular(-1.06, 0.17) * h(427., 10.);
    y -= 1.3 * angular(-0.72, 0.24) * h(435., 6.);
    y += angular(-1.45, 0.46) * h(428., 5.);
    y -= 0.42 * angular(-1.49, 0.32) * h(412., 12.) * (t * 39. + z * 0.09).cos();
    y += angular(FRAC_PI_2, 1.1)
        * (1.8 * g(z - 379. - 1.6 * x, 2.85) - 1.4 * g(z - 396. - 1.5 * x, 8.));
    y += 1.2 * angular(1.47, 0.14) * h(423., 7.) - 1.4 * angular(2.24, 0.18) * h(436., 6.);
    y -= 1.06 * h(446., 2.1) * angular(-1.41, 0.39);

    // Flexor ridges above the ankle and channels under the medial lip.
    y += h(100., 20.)
        * (0.92 * angular(2.08, 0.13) - 0.85 * angular(1.86, 0.18) + 1.2 * angular(1.63, 0.12));
    y -= h(84., 3.1) * (1.11 * angular(-1.48, 0.93) - 0.7 * angular(-2.16, 0.23));
    x += h(88., 14.) * (1.31 * angular(2.57, 0.17) - 0.85 * angular(2.9, 0.22));
    x += h(98., 16.) * (-0.8 * angular(0.06, 0.21) + 0.64 * angular(-0.51, 0.18));
    x += h(78., 12.) * (1.35 * angular(2.62, 0.17) - 0.68 * angular(2.86, 0.17));
    y += h(82., 10.) * (-1.8 * angular(2.56, 0.17) + 1.21 * angular(2.31, 0.13));
    y += h(81., 2.7) * angular(1.4, 0.82) - 0.66 * h(87., 2.6) * angular(1.65, 0.94);

    let relief = (0.19 * (11. * t + 0.13 * z).sin() * (0.35 * z + 7. * t).cos()
        + 0.16 * (23. * t - 0.28 * z).sin()
        + 0.11 * (33. * t + 0.17 * z).cos())
        * (h(428., 17.) + 0.68 * h(99., 15.));
    [x + relief * c, y + relief * s]
}

// Concave plafond, posterior lip and medial malleolus.
fn bottom(x: f64, y: f64) -> f64 {
    let u = x - 54.;
    let v = y - 0.11 * u;
    78. + 0.4 * g(v - 6., 2.) * g(x - 35., 3.) + 2.35 * g(v, 9.) - 0.36 * g(u - 4., 6.) * g(v, 11.)
        + 0.48 * g(u + 9., 4.) * g(v, 10.)
        - 0.95 * g(v - 14., 4.)
        - 19.3 / (1. + ((x - 40.) / 1.25).exp()) * g(v + 2., 15.)
        - 2.2 * g(x - 35., 4.) * g(v - 6., 4.)
}

// Unequal articular beds and central intercondylar eminence.
fn top(x: f64, y: f64) -> f64 {
    let u = x - 57.;
    let v = y + 8.;
    let medial = ((u + 18.7) / 15.).hypot((v - 1.2) / 21.);
    let lateral = ((u - 19.) / 14.2).hypot((v - 0.3) / 16.3);
    let rim = 1.22 * g(medial - 0.98, 0.145) + 1.15 * g(lateral - 0.99, 0.15);
    let relief = 1.62 * g(u - 19., 11.) * g(v, 9.) - 0.7 * g(u + 17., 13.) * g(v, 15.)
        + 0.82 * g(u + 4.9, 2.8) * g(v - 1.3, 4.);
    451. + rim + relief
        - 0.85 * g(u, 2.6) * g(v - 2., 4.)
        - 0.8 * g(v + 13., 3.) * g(u - 4., 4.)
        - 0.073 * v
        - 2.2 * g(u + 18., 11.) * g(v, 18.)
        - 1.05 * g(u - 19., 10.) * g(v, 15.)
        + 3.85 * (g(u + 5., 3.4) + 0.84 * g(u - 5., 3.5)) * g(v - 3., 6.)
        - 2.7 * g(u, 8.) * g(v + 10., 6.)
        - 2. * g(u, 8.) * g(v - 13., 6.)
}

fn smooth(points: &mut Vec<[f32; 3]>) {
    // In the original BMesh, undirected edges are grouped by the lower
    // vertex ID modulo eight, in face insertion order within each group.
    // Retain that summation order, including the seam and both poles.
    const GROUPS: usize = 8;
    let pole = points.len() - 2;
    let mut next = points.clone();
    for _ in 0..2 {
        let p = |i| Vec3::from_array(points[i]);
        let blend = |i, mean: Vec3| (p(i) * (1. - 0.42) + mean * 0.42).to_array();
        for (i, out) in next.iter_mut().take(pole).enumerate() {
            let start = i / N * N;
            let down = if start == 0 { pole } else { i - N };
            let up = if i + N >= pole { pole + 1 } else { i + N };
            let prev = start + (i + N - 1) % N;
            let next = start + (i + 1) % N;
            // Cap faces precede the loft, so their first rings encounter
            // their ascending edges before the descending ones.
            let (first, last) = if start == 0 || start == LAST_SHAFT_RING * N {
                (up, down)
            } else {
                (down, up)
            };
            let sum = if i == start {
                p(first) + p(next) + p(prev) + p(last)
            } else if next == start {
                p(next) + p(prev) + p(first) + p(last)
            } else if i.is_multiple_of(GROUPS) {
                p(first) + p(next) + p(last) + p(prev)
            } else {
                p(prev) + p(first) + p(next) + p(last)
            };
            *out = blend(i, sum * 0.25);
        }
        for (i, start) in [(pole, 0), (pole + 1, pole - N)] {
            let mut sum = Vec3::ZERO;
            for k in 0..GROUPS {
                // The distal fan starts at (pole, 0, N-1). Its closing
                // edge is the first edge encountered in the last group.
                let seam_first = start == 0 && k == GROUPS - 1;
                if seam_first {
                    sum += p(N - 1);
                }
                let end = start + N - usize::from(seam_first);
                for j in (start + k..end).step_by(GROUPS) {
                    sum += p(j);
                }
            }
            next[i] = blend(i, sum * (1. / N as f32));
        }
        std::mem::swap(points, &mut next);
    }
}

pub(super) fn build() -> Surface {
    let rows = stations::left();
    let levels = (0..34)
        .map(|i| 78. + i as f64 * (30. / 34.))
        .chain((0..115).map(|i| 108. + i as f64 * (237. / 115.)))
        .chain((0..=111).map(|i| 345. + i as f64 * (106. / 111.)));
    let mut vertices = Vec::with_capacity((LAST_SHAFT_RING + 1 + PROXIMAL_CAP) * N + 2);
    for z in levels {
        let row = section(&rows, z);
        let [_, cx, cy, ..] = row;
        // The cap rings reuse the endpoint outlines at successively
        // different radii. Evaluate the relief before radial rescaling.
        let outline: [[f64; 2]; N] =
            std::array::from_fn(|i| outline(row, TAU * i as f64 / N as f64 - FRAC_PI_2));
        let mut ring = |scale| {
            for &[dx, dy] in &outline {
                let (x, y) = (cx + scale * dx, cy + scale * dy);
                let mut height = z;
                if z < 105. {
                    height += (bottom(x, y) - 78.) * g(z - 78., 11.);
                }
                if z > 425. {
                    height += (top(x, y) - 451.) * g(451. - z, 10.);
                }
                vertices.push([x as f32, y as f32, height as f32]);
            }
        };
        if z == 78. {
            for i in 1..=DISTAL_CAP {
                ring(i as f64 / (DISTAL_CAP + 1) as f64);
            }
        }
        ring(1.);
        if z == 451. {
            for i in (1..=PROXIMAL_CAP).rev() {
                ring(i as f64 / (PROXIMAL_CAP + 1) as f64);
            }
        }
    }
    let rings = vertices.len() / N;
    vertices.extend([
        [54., 0., bottom(54., 0.) as f32],
        [57., -8., top(57., -8.) as f32],
    ]);
    smooth(&mut vertices);
    standing(
        &mut vertices,
        24.,
        &stations::LEFT_BASELINE,
        &stations::LEFT_WIDTHS,
    );

    // LT.py emits both cap strips before inserting the native loft quads.
    let strips = (0..DISTAL_CAP)
        .chain(LAST_SHAFT_RING..rings - 1)
        .chain(DISTAL_CAP..LAST_SHAFT_RING);
    Surface {
        vertices,
        triangles: triangles(N, rings, strips, true),
    }
}
