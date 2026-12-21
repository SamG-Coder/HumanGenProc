use super::{
    Ring, Surface, TAU, bounds, calibrate, connect,
    outline::{LEFT, radius},
    pose, sq,
};
use crate::sampling::Rng;
const SPANS: [f64; 2] = [29800. / 589., 27600. / 589.];
const RINGS: usize = 110;

fn ring(k: usize) -> (f64, usize) {
    let r = (k as f64 * TAU / (4 * RINGS) as f64).sin();
    (r, ((r * 510.).round_ties_even() as usize).max(1))
}

pub(super) fn polygon_ids(count: usize) -> Vec<u32> {
    let mut ids = Vec::with_capacity(count);
    let mut next = 0;
    let mut m = ring(0).1;
    for k in 1..=2 * RINGS {
        let n = ring(k).1;
        if m == 1 || n == 1 {
            // At either pole the final quad collapses to a triangle.
            let end = next + m.max(n) as u32;
            ids.extend(next..end);
            next = end;
        } else {
            // A pair of rings shares gcd(m, n) angular boundaries. Each
            // interval ends with a quad preceded by m/g + n/g - 2 triangles.
            let (mut g, mut b) = (m, n);
            while b != 0 {
                (g, b) = (b, g % b);
            }
            let polygons = ((m + n) / g - 1) as u32;
            for _ in 0..g {
                ids.extend(next..next + polygons);
                next += polygons;
                ids.push(next - 1);
            }
        }
        m = n;
    }
    assert_eq!(ids.len(), count);
    ids
}

pub(super) fn build() -> Surface {
    let outer = LEFT.sample(720, u32::MAX);
    let inner = LEFT.sample(720, 5);
    let mut points = Vec::with_capacity(71438);
    let mut tris = Vec::with_capacity(142872);
    let mut last = None;
    let mut rim = 0;
    for k in 0..=2 * RINGS {
        let (r, count) = ring(k);
        if k == RINGS {
            rim = points.len();
        }
        let ring = Ring::new(points.len(), count);
        for i in 0..count {
            let a = i as f64 * (TAU / count as f64);
            let d = r * radius(&outer, a);
            points.push([d * a.cos(), r, d * a.sin()]);
        }
        if let Some(a) = last {
            connect(a, ring, false, &mut tris);
        }
        last = Some(ring);
    }
    calibrate(&mut points, 0, SPANS[0], 0.);
    calibrate(&mut points, 2, SPANS[1], 0.);
    let mut rng = Rng::new();
    let waves: [[f64; 2]; 47] =
        std::array::from_fn(|_| std::array::from_fn(|_| -5. + 10. * rng.random()));
    for (i, p) in points.iter_mut().enumerate() {
        let [x, r, z] = *p;
        let low = x.hypot(z) / radius(&inner, z.atan2(x));
        let r2 = sq(r) + (sq(low) - sq(r)) * fade((1. - r) / 0.17);
        let shell = (1. - r2).clamp(0., 1.);
        let q = (x - 0.08 * z) / (1. + 0.012 * z)
            + 0.19 * (0.41 * z + 0.36 * x).sin()
            + 0.11 * (0.74 * z - 0.31 * x).cos();
        let rough = waves
            .iter()
            .map(|&[u, v]| 0.019 * (u * x + v * z + (0.37 * u * z + 0.72 * x).sin()).sin())
            .sum::<f64>()
            * (0.85 + 0.27 * (0.38 * x + 0.61 * z).cos());
        p[1] = if i < rim {
            -anterior(x, z, q, rough) * shell.powf(0.46)
        } else {
            posterior(x, z, q, r, rough) * shell.powf(0.39)
        };
    }
    let (lo, hi) = bounds(&points, 1);
    for p in &mut points {
        p[0] += 57.;
        p[1] = -63. + 24. * (p[1] - lo) / (hi - lo);
        p[2] += 474.;
    }
    pose(points, SPANS, 24., 10., tris)
}

fn fade(v: f64) -> f64 {
    let v = v.clamp(0., 1.);
    v * v * (3. - 2. * v)
}

fn anterior(x: f64, z: f64, q: f64, rough: f64) -> f64 {
    let bell = |a: f64, b: f64, w: f64, h: f64| (-sq((x - a) / w) - sq((z - b) / h)).exp();
    let fibres = 0.22 * (3.24 * q + (1.15 * q).sin()).sin()
        + 0.15 * (1.68 * q + 0.58 * (0.3 * z).sin()).cos()
        + 0.095 * (5.13 * q + 0.21 * z).sin();
    let mut val = rough + fibres * (0.44 + 0.84 * bell(0., 2., 16., 18.));
    val += 0.99 * bell(4., 11., 9., 7.) + 0.55 * bell(2., -9., 11., 6.)
        - 0.60 * bell(-11., 6., 7., 8.);
    // Tapered superior spurs and ridges at the ligament insertion.
    for (a, b, w, h, height) in [
        (-12., 9., 0.8, 6., 0.6),
        (-8., 12., 0.8, 6., 0.9),
        (-4., 14., 1.04, 4., 0.9),
        (-1., 13., 0.74, 5., 1.15),
        (2., 14., 0.78, 5., 1.7),
        (4.3, 13., 1.22, 5., 2.15),
        (7.7, 14., 0.86, 4., 1.85),
        (10., 12., 1., 5., 1.14),
        (13., 9., 0.8, 4., 0.91),
        (-7., -6., 0.78, 5., 0.75),
        (-3.5, -7., 0.85, 5., 1.1),
        (-1., -9., 0.8, 4., 0.7),
        (2., -7., 0.86, 4., 0.92),
        (5., -8., 0.77, 4., 1.3),
        (8., -7., 0.9, 4., 1.1),
        (10., -6., 0.87, 4., 0.82),
    ] {
        let offset = z - b;
        let dx = x - a - (0.054 + a * 0.013) * offset - 0.16 * (0.94 * z + 0.45 * a).sin();
        let sign = if b > 0. { 1. } else { -1. };
        let width = w * (0.87 - 0.28 * (offset * sign / 2.6).tanh());
        val += (1.23 + 0.18 * (0.65 * z + 0.82 * x).cos())
            * height
            * (-sq(dx / width) - sq((offset / h) * (1. + 0.48 * (sign * offset).tanh()))).exp();
        val -= 0.25 * height * (-sq((dx - 0.97 * w) / (0.62 * w)) - sq(offset / h)).exp();
    }
    // Vascular pit landmarks in the plate crop.
    for (px, py, size) in [
        (49, 104, 0.75),
        (69, 108, 0.89),
        (47, 141, 0.68),
        (45, 173, 0.8),
        (52, 180, 0.8),
        (64, 185, 0.7),
        (136, 122, 0.5),
        (145, 135, 0.5),
        (166, 117, 0.49),
        (167, 129, 0.58),
        (180, 158, 0.64),
        (197, 134, 0.57),
        (214, 149, 0.6),
        (282, 145, 0.79),
        (284, 134, 0.55),
        (141, 161, 0.49),
    ] {
        let ax = f64::from(px - 160) / 5.89;
        let az = f64::from(148 - py) / 5.89;
        val += 0.18 * bell(ax, az, 1.46 * size, 1.9 * size)
            - 1.49
                * (-sq((x - ax + 0.15 * (z - az)) / (0.84 * size)) - sq((z - az) / (1.31 * size)))
                    .exp();
    }
    11.9 + val - 1.15 * bell(0., -19., 13., 6.)
}

fn posterior(x: f64, z: f64, q: f64, r: f64, rough: f64) -> f64 {
    let bell = |a: f64, b: f64, w: f64, h: f64, s: f64| {
        (-sq((x - a - s * (z - b)) / w) - sq((z - b) / h)).exp()
    };
    let d = x + 2.55 - 0.072 * z - 0.48 * (0.21 * z).sin();
    let lateral = fade((d + 1.8) / 3.6);
    let ridge = (d * d + sq(1.19)).sqrt() - 1.19;
    let art = fade((z + 12.2 - 0.009 * d * d - 0.04 * x) / 6.3);
    let mut field = 13.3 - ridge * (0.71 - 0.215 * lateral) + 0.019 * ridge * ridge;
    field -= 1.17 * bell(9., 3., 6.7, 11., 0.) + 1.13 * bell(-9., 2., 3.8, 9., 0.);
    field += 1.66 * bell(-14., 4., 1.6, 15., 0.073) - 1.17 * fade((-x - 15.) / 4.);
    field += 0.30 * bell(2., 12., 20., 3.7, 0.) + 0.23 * bell(-1., 0.6, 18., 3., 0.)
        - 0.14 * bell(1., 5., 16., 2., 0.);
    field -= 0.7 * bell(-1., 20., 16., 2.2, 0.);
    field +=
        rough * (0.18 + 0.80 * fade((r - 0.75) / 0.19)) + 0.53 * bell(-3., 3., 1.78, 14., 0.065);
    let low = 7.95 + 0.18 * (q * 1.8).sin() + rough + 0.92 * bell(-1., -16., 10., 3., 0.)
        - 0.45 * bell(-5., -11., 8., 1.8, 0.);
    low + (field - low) * art
}
