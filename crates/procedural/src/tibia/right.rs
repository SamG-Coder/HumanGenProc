//! The standing assembly uses PSN511/checks/RT/refine.py's 136-segment
//! version. The later final.py also changes the ridge and plateau relief.

use super::{
    Surface, g, section, standing,
    stations::{self, RIGHT},
    triangles,
};
use std::f64::consts::TAU;

pub(super) const N: usize = 136;

// The native loft samples a monotone cubic twelve times per interval.
// RT.py then interpolates the cardinal axes of those sampled rings linearly.
fn axes() -> Vec<[f64; 5]> {
    const STEPS: usize = 12;
    let slope = |i: usize, column: usize| {
        let dz = |j: usize| RIGHT[j + 1][0] - RIGHT[j][0];
        let derivative = |j: usize| (RIGHT[j + 1][column] - RIGHT[j][column]) / dz(j);
        if i == 0 {
            return derivative(i);
        }
        if i == RIGHT.len() - 1 {
            return derivative(i - 1);
        }
        let d0 = derivative(i - 1);
        let d1 = derivative(i);
        if d0 * d1 <= 0. {
            return 0.;
        }
        let a = 2. * dz(i) + dz(i - 1);
        let b = dz(i) + 2. * dz(i - 1);
        (a + b) / (a / d0 + b / d1)
    };
    let mut samples = Vec::with_capacity((RIGHT.len() - 1) * STEPS + 1);
    for (i, pair) in RIGHT.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let dz = b[0] - a[0];
        for step in 0..STEPS {
            let t = step as f64 / STEPS as f64;
            samples.push(std::array::from_fn(|j| {
                if j == 0 {
                    return a[0] + step as f64 * (dz / STEPS as f64);
                }
                a[j] + (b[j] - a[j]) * t * t * (3. - 2. * t)
                    + dz * t * (1. - t) * ((1. - t) * slope(i, j) - t * slope(i + 1, j))
            }));
        }
    }
    samples.push(RIGHT[RIGHT.len() - 1]);
    samples
}

fn outline([z, _, _, w, d]: [f64; 5], t: f64) -> [f64; 2] {
    let (s, c) = t.sin_cos();
    let h = |center, span| g(z - center, span);
    let anterior = (-s).max(0.);
    let posterior = s.max(0.);
    let shaft = (1. + ((z - 120.) / 43.).tanh()) * (1. + ((397. - z) / 32.).tanh()) * 0.25;
    let angle = t - 0.29 * (290. - z) / 200. - 0.08 * ((z - 150.) / 61.).sin();

    // Rounded triangular section, with a sharp anterior crest.
    let tri = (3. * angle).sin();
    let mut f =
        1. + shaft * (0.112 * tri + 0.033 * (2. * tri.powi(2) - 1.) + 0.025 * (2. * t).cos());
    f += shaft * 0.112 * (67. * (-angle.sin() - 1.)).exp();
    f -= (0.054 * h(92., 36.) + 0.07 * h(447., 21.)) * (4. * t).cos();
    let mut x = w * c * f;
    let mut y = d * s * f;

    // Distal notch, proximal fibular facet and intercondylar notches.
    x += g(x + 22., 10.) * g(y - 2., 8.) * h(88., 17.) * 5.4;
    x += g(x + 30., 11.) * g(y - 11., 11.) * h(430., 10.) * 4.8;
    y += h(450., 24.)
        * (5. * g(x + 1., 10.) * g(y + 24., 9.) - 10. * g(x + 1., 11.) * g(y - 23., 10.)
            + 1.9 * c * s);
    y -= g(x + 3., 9.) * g(y + 22., 11.) * (7.4 * h(413., 15.) + 2.7 * h(394., 19.));
    y -= g(x + 23., 8.) * g(y + 16., 8.) * h(426., 8.) * 4.;

    // Condylar lobes, neck and anterior attachments.
    let q = h(445., 16.);
    y += q * (3.8 * g(x - 19., 12.) + 1.8 * g(x + 22., 10.)) * posterior.powi(2);
    y -= q * (3.5 * g(x - 18., 11.) + 2.9 * g(x + 21., 12.)) * anterior.powi(2);
    y += 1.5 * h(431., 4.) * posterior.powi(3);
    y += 2.9 * h(429., 6.) * g(x + 3., 12.) * anterior;
    y -= anterior.powi(2)
        * (2.5 * g(x + 3., 8.) * h(411., 10.)
            + 0.5 * (x * 2. + 0.025 * z).cos() * g(x + 2., 10.) * h(413., 12.));
    y += 1.8 * g(x + 13., 4.) * h(408., 16.) * anterior;
    y -= 1.4 * g(x - 11., 5.) * h(408., 16.) * anterior;

    // Interosseous crest, oblique soleal line, nutrient depression and sulci.
    x -= shaft * 1.6 * (55. * (-(angle - 0.36).cos() - 1.)).exp();
    x += shaft * 1.25 * (12. * (-(angle - 0.82).cos() - 1.)).exp();
    y += posterior.powi(2)
        * (2.15 * g(z - 373. + 2.4 * x, 5.) * h(373., 47.) - 1.6 * h(352., 5.) * g(x + 6., 2.)
            + 0.8 * g(x - 1. + 0.14 * (z - 349.), 2.3) * h(327., 32.));
    y += posterior.powi(2) * h(101., 27.) * (0.95 * g(x - 5., 2.8) - 1.05 * g(x - 10., 3.));
    y -= anterior.powi(2) * (1.1 * h(84., 2.6) - 1.2 * h(91., 5.));

    let relief = 1.
        + 0.007 * (t * 5. + 0.07 * z).sin()
        + 0.005 * (t * 8. - 0.11 * z).cos()
        + 0.003 * (t * 11. + 0.2 * z).sin()
        + 0.0037 * (t * 17. + 0.112 * z).sin() * (t * 5. + 0.23 * z).cos()
        + 0.0027 * (t * 26. + 0.54 * z).sin() * h(412., 20.);
    x *= relief;
    y *= relief;
    if z > 425. {
        let rim = h(446., 2.3);
        x += 0.63 * rim * c;
        y += 1.05 * rim * s;
    }
    [x, y]
}

fn joint(x: f64, mut y: f64, mut z: f64, cx: f64, cy: f64) -> [f32; 3] {
    if z > 420. {
        // Plateau with two spines, sloping articular surfaces and raised rims.
        let spot = |a, b, w, d| g(x - a, w) * g(y - b, d);
        let medial = ((x - 20.) / 15.).hypot(y / 22.);
        let lateral = ((x + 21.) / 15.).hypot((y - 1.) / 19.);
        let mut height = 6.1 * spot(5., 1., 3.5, 7.) + 5.1 * spot(-5., 3., 3.6, 6.);
        height -= 2.4 * spot(20., 0., 12., 16.) + 1.3 * spot(-21., 0., 12., 14.);
        height -= 2. * spot(0., -13., 8., 6.) + 1.9 * spot(0., 13., 7., 6.);
        height += 1.08 * g(medial - 0.92, 0.125) + 0.91 * g(lateral - 0.93, 0.15);
        height += 0.7 * spot(-20., 1., 9., 8.) - 0.62 * spot(19., -2., 10., 13.);
        z += g(z - 451., 13.) * (height - 0.048 * y);
    } else if z < 129. {
        // Plafond and medial malleolus with a posterior tendon channel.
        let down = (1. + ((x - 13.6) / 2.2).tanh()) * 0.5;
        let extension = down * (15. + 3. * g(x - 19., 4.)) * g(y + 3., 17.);
        y -= 2.3 * g(x - 16., 3.3) * g(y - 12., 5.) * g(z - 81., 17.);
        z += g(z - 78., 21.)
            * ((2.7 * g(y + 1., 11.) - 0.7 * g(x + 4., 3.)) * (1. - down) - extension);
    }
    [(cx + x) as f32, (cy + y) as f32, z as f32]
}

pub(super) fn build() -> Surface {
    let grid = axes();
    let mut vertices = Vec::with_capacity(343 * N + 2);
    let mut poles = Vec::with_capacity(2);
    // numpy.arange derives its actual increment from the first two values.
    let levels = [
        (78., 0.85, 33),
        (106., 2., 30),
        (166., 2.6, 71),
        (350., 1.25, 41),
        (401., 0.62, 81),
        (451., 0., 1),
    ]
    .into_iter()
    .flat_map(|(start, step, count)| {
        let increment = (start + step) - start;
        (0..count).map(move |i| start + i as f64 * increment)
    });
    for z in levels {
        let row = section(&grid, z);
        let [_, mut cx, mut cy, ..] = row;
        cx += 1.2 * g(z - 215., 66.) - 0.85 * g(z - 340., 45.);
        cy -= 1.65 * g(z - 286., 91.);
        let outline: [[f64; 2]; N] =
            std::array::from_fn(|i| outline(row, TAU * i as f64 / N as f64));
        let mut ring = |scale: f64| {
            vertices.extend(
                outline
                    .iter()
                    .map(|&[x, y]| joint(x * scale, y * scale, z, cx, cy)),
            );
        };
        if z == 78. {
            poles.push(joint(0., 0., z, cx, cy));
            for i in 1..38 {
                ring(i as f64 / 38.);
            }
        }
        ring(1.);
        if z == 451. {
            for i in (1..50).rev() {
                ring(i as f64 / 50.);
            }
            poles.push(joint(0., 0., z, cx, cy));
        }
    }
    let rings = vertices.len() / N;
    vertices.extend(poles);
    standing(
        &mut vertices,
        -24.,
        &stations::RIGHT_BASELINE,
        &stations::RIGHT_WIDTHS,
    );
    Surface {
        vertices,
        triangles: triangles(N, rings, 0..rings - 1, false),
    }
}
