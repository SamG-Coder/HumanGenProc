use super::{
    Ring, Surface, TAU, bounds, calibrate, connect,
    outline::{RIGHT, radius},
    pose, sq,
};
const SPANS: [f64; 2] = [29700. / 589., 27300. / 589.];
const RINGS: usize = 112;

pub(super) fn build() -> Surface {
    let outline = RIGHT.sample(2048, u32::MAX);
    let mut points = Vec::with_capacity(44067);
    let mut tris = Vec::with_capacity(88130);
    let mut ring = |i: usize, n: usize, back: bool| {
        let count = (i * 5).max(1);
        let ring = Ring::new(points.len(), count);
        let u = i as f64 / n as f64;
        let r = u * (1. + 0.89 * u.powi(4) * (1. - u));
        for k in 0..count {
            let t = TAU * k as f64 / count as f64;
            let d = radius(&outline, t) * r;
            let x = d * t.cos();
            let mut z = d * t.sin();
            let seam = 0.056 * z - 0.024 * x + 0.22 * (t * 7.).sin() * r.powi(3);
            let y = if back {
                seam + posterior(x, z) * (1. - r.powf(3.8)).max(0.).powf(0.51)
            } else {
                let (thickness, relief) = anterior(x, z);
                let f = (1. - r * r).max(0.).powf(0.48);
                z += 0.31 * relief * f;
                seam - thickness * f
            };
            points.push([x, y, z]);
        }
        ring
    };
    let rim = ring(RINGS, RINGS, true);
    for (back, n) in [(false, RINGS), (true, 71)] {
        let mut last = ring(0, n, back);
        for i in 1..=n {
            let next = if i == n { rim } else { ring(i, n, back) };
            connect(last, next, back, &mut tris);
            last = next;
        }
    }
    let shift = 39. + bounds(&points, 1).1;
    for p in &mut points {
        p[0] -= 57.;
        p[1] -= shift;
        p[2] += 474.;
    }
    calibrate(&mut points, 0, SPANS[0], -57.);
    calibrate(&mut points, 2, SPANS[1], 474.);
    pose(points, SPANS, -24., 7., tris)
}

fn g(x: f64, width: f64) -> f64 {
    (-sq(x / width)).exp()
}

// The frame-240 body retained the earlier relief pass. Its ridge falloff,
// fibre envelope, roughness frequencies and facet edge height differ from
// the last standalone RP.py. These scalar parameters were recovered by
// fitting the original fields against the body with the full photo outline.
fn ridge(x: f64, z: f64) -> f64 {
    let x = (x - 0.055 * z) / (0.61_f64).max(1. + 0.013 * z);
    let mut relief = 0.;
    for (i, (xc, zc, h, w)) in [
        (-14., 12., 0.8, 0.68),
        (-11., 14., 2.15, 0.76),
        (-8.75, 15.4, 3.12, 0.78),
        (-6.4, 13.1, 2., 0.66),
        (-4.4, 14.9, 3.4, 0.91),
        (-1., 15.3, 2.7, 0.81),
        (2., 12., 1.6, 0.65),
        (4., 13., 1.55, 0.84),
        (7., 11., 1.62, 0.77),
        (9.2, 8., 0.85, 0.83),
        (11., 9., 0.6, 0.72),
    ]
    .into_iter()
    .enumerate()
    {
        let i = i as f64;
        let dx = x - xc
            + 0.045 * (z - zc)
            + 0.21 * (0.51 * z + i).sin()
            + 0.055 * (1.4 * z + 2. * i).sin();
        if dx.abs() > 3. * w {
            continue;
        }
        let dz = z - zc;
        let width = w * (1. - 0.28 * g(dz, 1.6));
        relief += h * g(dx, width) * g(dz, if dz > 0. { 0.83 } else { 6.6 + 0.9 * i.sin() });
    }
    relief
}

fn anterior(x: f64, z: f64) -> (f64, f64) {
    let u = (x + 0.02 * z) / (0.64_f64).max(1. + 0.018 * z);
    let q = u + 0.23 * (z * 0.55 + u * 0.62).sin() + 0.07 * (z * 1.32 + 0.83 * x).sin();
    let rough = 0.043 * (5.7 * x + 0.43 * z.sin()).sin() * (3.58 * z + 1.8 * x).cos()
        + 0.03 * (6.4 * x + 4.9 * z).sin();
    let fibres = (0.19 * (2.84 * q + 0.12 * z).sin()
        + 0.14 * (4.54 * q - 0.11 * z).sin()
        + 0.14 * (1.58 * q + 0.4 * (z * 0.6).sin()).sin())
        * (0.29 + g(z + 11., 5.3) + 0.72 * g(z - 9., 7.))
        * g(x, 17.);
    let mut pores = 0.;
    for (n, (i, j)) in [
        (-12., -3.),
        (-9., -1.),
        (-6., 0.65),
        (-4., -1.),
        (0., 1.),
        (3., 0.),
        (7., -2.),
        (16., 3.),
        (19., 6.),
        (-16., 5.),
        (-10., -12.),
        (-18., 3.),
        (-20., 5.),
        (-16., -3.),
        (11., 1.),
        (14., -4.),
        (18., 1.),
        (-7., 7.),
        (-3., 9.),
        (-9., -5.),
        (-5., -13.),
        (3., -14.),
        (-11., 9.),
        (10., 4.),
    ]
    .into_iter()
    .enumerate()
    {
        if (x - i).abs() < 2. {
            let n = n as f64;
            pores += (0.83 + 0.35 * (n * 4.1).sin())
                * g(x - i - 0.13 * (z - j), 0.41 + 0.08 * (n * 1.3).cos())
                * g(z - j, 0.7 + 0.22 * n.sin());
        }
    }
    let relief = ridge(x, z);
    let thickness =
        11.1 + rough + fibres + relief - pores - 0.68 * g(z + 0.5, 2.7) * g(x + 2., 14.)
            + 0.48 * g(z + 10., 6.) * g(x + 1., 7.);
    (thickness, relief)
}

fn posterior(x: f64, z: f64) -> f64 {
    let d = x - 2.65 - 0.072 * z - 0.49 * (0.21 * z).sin();
    let mut f = 11.7 - 0.26 * ((d * d + 3.).sqrt() - 1.) + 0.77 * g(d, 2.4);
    f -= 1.64 * g(d + 10., 6.55) + 1.28 * g(d - 8.75, 4.8);
    f += 0.83 * g(d - 13.2, 1.92) - 0.37 * (d - 14.).max(0.);
    f += 0.25 * g(z - 8. + 0.13 * d, 4.4) + 0.17 * g(z + 0.11 * d, 3.)
        - 0.25 * g(z - 4. + 0.12 * d, 1.85);
    let low = z + 8.4 + 0.029 * x - 0.009 * x * x;
    let top = 17.8 - z - 0.013 * sq(x + 3.);
    let edge = low.min(top).min(20.5 - x.abs() - 0.025 * sq(z - 4.));
    f += 0.45 * g(edge, 1.3);
    f -= 4.35 / (1. + (low * 1.2).exp())
        + 0.69 * g(low + 3.5, 2.11)
        + 1.4 / (1. + (top * 1.6).exp());
    f += ((0.16 * (2. * x + 0.19 * z).sin() + 0.12 * (3.12 * x + 0.46 * z).sin())
        * g(low + 6., 4.)
        + 0.15 * (x * 1.71 + 0.71 * z).cos() * g(top + 3., 3.)
        + 0.048 * (3.7 * x + 0.5 * z).cos() * (3. * z).sin())
        / (1. + (edge * 2.).exp());
    f
}
