//! PSN511 model/RC.py. Each station encodes lateral offset, posterior
//! ordinate, height, AP and vertical radii, inclination and SC facet tilt.
use super::{Surface, bell as g, canonical, loft, quad, ridge};
use std::f64::consts::TAU;

const KEYS: [[f64; 7]; 23] = [
    [20.1, -72.0, 1416.5, 0.0, 0.0, 0.0, -0.84],
    [20.3, -72.0, 1416.5, 6.0, 6.0, 0.0, -0.84],
    [21.0, -72.0, 1416.6, 10.1, 9.3, 0.0, -0.84],
    [23.0, -72.3, 1416.8, 12.4, 11.2, 0.0, -0.82],
    [26.0, -72.8, 1417.5, 13.1, 12.3, -0.04, -0.68],
    [32.0, -74.0, 1418.5, 12.0, 11.8, -0.16, -0.43],
    [39.0, -76.7, 1420.0, 10.4, 10.1, -0.29, -0.16],
    [49.0, -79.3, 1422.0, 9.1, 8.9, -0.13, 0.0],
    [59.0, -79.6, 1423.0, 8.4, 8.3, 0.105, 0.0],
    [71.0, -76.0, 1424.3, 7.9, 8.05, 0.49, 0.0],
    [81.0, -68.2, 1426.0, 7.25, 7.55, 0.80, 0.0],
    [93.0, -54.0, 1429.0, 6.9, 7.3, 0.92, 0.0],
    [105.0, -36.0, 1433.2, 7.25, 7.15, 0.97, 0.0],
    [115.0, -21.4, 1437.8, 8.65, 6.8, 0.91, 0.0],
    [124.0, -10.1, 1440.7, 10.8, 6.4, 0.79, 0.0],
    [133.0, -2.0, 1443.5, 12.0, 5.8, 0.61, 0.0],
    [142.0, 2.65, 1445.4, 11.2, 5.65, 0.32, 0.0],
    [149.0, 4.0, 1446.0, 10.65, 5.65, 0.08, 0.0],
    [154.0, 4.0, 1446.0, 10.2, 5.45, 0.0, 0.06],
    [156.0, 4.0, 1446.0, 8.95, 4.8, 0.0, 0.08],
    [156.7, 4.0, 1446.0, 7.4, 3.95, 0.0, 0.09],
    [156.8, 4.0, 1446.0, 4.0, 2.0, 0.0, 0.09],
    [156.95, 4.0, 1446.0, 0.0, 0.0, 0.0, 0.09],
];
pub(super) const N: u32 = 112;
const STEPS: usize = 21;

fn point([mut x, y, z, u, v, a, b]: [f64; 7], t: f64, q: f64) -> [f32; 3] {
    let (sin, cos) = (f64::sin, f64::cos);
    let k = ((t - 2.) * 0.6).min((20. - t) * 0.55).clamp(0., 1.);
    let patch = |cx, w, angle, rad| g(x - cx, w) * ridge(q - angle, rad);
    let crest = |cx, w, ang: f64, slope: f64, rad| {
        patch(
            cx,
            w,
            ang + slope * (x - cx) + 0.079 * sin(0.325 * x + ang),
            rad,
        )
    };
    let taper = (t * 0.58).min((22. - t) * 0.6).clamp(0., 1.);
    let rough = 0.08 * sin(1.37 * x + 7.0 * q)
        + 0.06 * cos(0.34 * x + 19.0 * q)
        + 0.04 * sin(0.79 * x - 14.0 * q);
    // Medial rounded triangular cross section, and long cortex ridges
    let change = 0.082 * g(x - 45.0, 33.0) * cos(3.0 * q + 0.015 * x)
        + 0.036 * g(x - 91.0, 34.0) * cos(2.0 * q + 0.03 * x);
    let mut d = rough
        + change * u.min(v)
        + 0.41 * patch(52.0, 23.0, 3.0, 0.19)
        + 0.52 * patch(132.0, 14.0, 3.25, 0.22);
    // Irregular anterosuperior periosteal response and local sternoclavicular marginal lipping
    d += patch(36.0, 9.0, 2.37, 0.43)
        * (1.22
            + 0.21 * sin(2.2 * x + 4.0 * q + 0.73 * cos(9.0 * q + 0.5 * x))
            + 0.23 * sin(17.0 * q - 0.46 * x)
            + 0.18 * cos(28.0 * q + 0.72 * x));
    d += 0.55 * g(t - 3.5, 0.7) * (0.8 + 0.24 * sin(7.0 * q));
    // Costoclavicular impression, subclavian groove, conoid tubercle and trapezoid line
    d += -0.98 * patch(39.0, 8.0, 4.77, 0.46) + 0.53 * patch(42.0, 10.0, 5.26, 0.2);
    d += -1.37 * patch(81.0, 25.0, 4.74, 0.36)
        + 0.41 * patch(81.0, 23.0, 5.19, 0.15)
        + 0.32 * patch(79.0, 24.0, 4.25, 0.17);
    d += 3.15 * patch(122.0, 5.1, 5.34, 0.37)
        + 1.47 * patch(134.0, 12.0, 5.23 - 0.065 * (x - 123.0), 0.22);
    // Long attachment scars on pectoral, trapezial and deltoid margins.
    d += 1.06 * crest(60.0, 25.0, 3.12, 0.013, 0.25) + 0.66 * crest(50.0, 20.0, 3.53, 0.016, 0.16);
    d += 0.7 * crest(44.0, 17.0, 1.1, 0.027, 0.2) + 0.44 * crest(34.0, 12.0, 1.67, 0.009, 0.19);
    d += 1.36 * crest(128.0, 12.0, 3.24, -0.014, 0.27)
        + 0.61 * crest(136.0, 13.0, 2.88, -0.017, 0.16);
    d += 1.13 * crest(131.0, 14.0, 0.11, -0.014, 0.23)
        + 0.68 * crest(140.0, 9.0, -0.33, 0.016, 0.24);
    d -= 0.83 * patch(135.0, 8.0, 1.56, 0.48);
    d += 0.49 * crest(98.0, 24.0, 2.71, -0.013, 0.16) + 0.58 * crest(85.0, 22.0, 6.12, 0.013, 0.18);
    d += 0.91 * crest(44.0, 10.0, 4.24, -0.007, 0.17) - 0.7 * patch(40.0, 5.0, 4.8, 0.38);
    d += 0.5 * crest(74.0, 18.0, 5.22, -0.006, 0.14) - 0.42 * crest(69.0, 16.0, 4.65, 0.012, 0.16);
    d += 0.75 * crest(122.0, 4.0, 5.51, -0.033, 0.26)
        + 0.57 * crest(131.0, 10.0, 4.75, -0.072, 0.13);
    d -= 1.0 * crest(87.0, 1.4, 5.68, 0.13, 0.10);
    // Narrow, interrupted cortical striae following attachment arcs.
    let phase = q + 0.091 * sin(0.21 * x + sin(3.0 * q)) + 0.028 * cos(0.43 * x + 4.0 * q);
    let r = g(x - 38.0, 17.0) + g(x - 133.0, 16.0);
    d += (0.52 + r)
        * (0.11 * sin(13.0 * phase + 0.16 * x)
            + 0.071 * sin(22.0 * phase - 0.24 * x)
            + 0.048 * cos(31.0 * q + 0.71 * x));
    d += r
        * (0.085 * cos(24.0 * phase + 1.41 * x) * sin(0.92 * x) + 0.063 * cos(37.0 * q - 1.19 * x));
    d += patch(35.0, 8.0, 2.27, 0.46)
        * (0.57 + 0.35 * sin(2.0 * x + 15.0 * q) + 0.2 * cos(32.0 * q - 1.72 * x));
    d += g(t - 3.4, 0.66) * (0.47 + 0.25 * sin(8.0 * q) + 0.22 * sin(5.0 * q - 0.3));
    d += g(t - 17.85, 0.76) * (0.53 + 0.21 * sin(7.0 * q) + 0.12 * sin(4.0 * q));
    d += 0.5 * patch(143.0, 8.0, 2.99, 0.43) - 0.56 * patch(148.0, 4.0, 1.47, 0.25);
    let angle = 0.059 * sin(4.0 * q - 0.32) + 0.037 * cos(3.0 * q + 0.55);
    let ap = (u * (1.0 + angle * g(x - 25.0, 11.0) * taper) + d * k) * cos(q);
    let si = (v * (1.0 + angle * g(x - 25.0, 11.0) * taper) + d * k) * sin(q);
    // SC saddle and reported right SC macroporosity. Individual pits inferred.
    if t < 4. {
        let mut saddle = 0.0048 * ap.powi(2) - 0.0031 * si.powi(2);
        for [cy, cz, radius, depth] in [
            [-4.7, 1.0, 1.15, 1.1],
            [-5.8, 3.0, 0.73, 0.64],
            [-1.3, 5.3, 0.86, 0.82],
            [3.2, 3.7, 0.81, 0.67],
            [1.1, 2.4, 0.56, 0.51],
            [5.9, 0.6, 1.0, 0.75],
            [1.0, -3.0, 1.32, 0.97],
            [-2.3, -4.4, 0.8, 0.71],
            [-3.0, -1.35, 0.62, 0.45],
        ] {
            saddle += depth
                * g(ap - cy + 0.18 * sin(3.0 * si), radius * 0.84)
                * g(si - cz + 0.11 * sin(4.0 * ap), radius * 0.94);
        }
        saddle += 0.026 * sin(ap * 2.1 + si + 0.61 * cos(ap * 1.44)) * cos(2.9 * si)
            + 0.024 * cos(1.84 * ap - 0.83 * si + 0.85 * sin(si * 1.75))
            + 0.046 * sin(ap * 3.64 + 0.97 * si) * sin(4.0 * si);
        saddle -= 0.27 * g(t - 1.79, 0.245) * (0.91 + 0.3 * cos(q * 8.0) + 0.25 * sin(13.0 * q));
        x += saddle * ((4.0 - t) / 1.5).min(1.0);
    }
    if t >= 18. {
        x += 0.26 * g(t - 19.1, 0.8) * (sin(4. * q) + 0.6 * sin(7. * q));
    }
    canonical(
        -(x - ap * sin(a) + 0.64 * b * si + 2. * g(x - 20., 15.)),
        y + ap * cos(a),
        z + si + 0.11 * ap * g(x - 124., 19.),
    )
}

// Catmull-Rom governs the caps and the tilt angles along the entire shaft.
// Between stations 3 and 19 the five section parameters come from the loft.
fn profile(keys: &[[f64; 7]], step: usize) -> [f64; 7] {
    let i = (step / STEPS).min(keys.len() - 2);
    let p = step as f64 / STEPS as f64 - i as f64;
    let mut result = std::array::from_fn(|j| {
        let [a, b, c, d] =
            [i.saturating_sub(1), i, i + 1, (i + 2).min(keys.len() - 1)].map(|k| keys[k][j]);
        b + 0.5 * p * (c - a + p * (2. * a - 5. * b + 4. * c - d + p * (3. * (b - c) + d - a)))
    });
    if (3 * STEPS..=(keys.len() - 4) * STEPS).contains(&step) {
        result[..5].copy_from_slice(&loft(&keys[3..keys.len() - 3], step - 3 * STEPS, STEPS));
    }
    result
}

pub(super) fn generate() -> Surface {
    let keys = KEYS.map(|[x, y, z, u, v, a, b]| {
        [
            x,
            y + 3.4 * g(x - 92., 23.) + 1.2 * g(x - 131., 13.),
            z - 5.2 * g(x - 64., 25.) + 3.45 * g(x - 122., 16.),
            u,
            v,
            a,
            b,
        ]
    });
    let end = (keys.len() - 1) * STEPS;
    let count = (end - 1) * N as usize;
    let mut mesh = Surface {
        vertices: Vec::with_capacity(count + 2),
        triangles: Vec::with_capacity(2 * count),
    };
    for step in 0..=end {
        let section = profile(&keys, step);
        let t = step as f64 / STEPS as f64;
        let samples = if step == 0 || step == end { 1 } else { N };
        for j in 0..samples {
            mesh.vertices
                .push(point(section, t, TAU * f64::from(j) / f64::from(N)));
        }
    }
    // The original BMesh normal pass reverses winding about the first
    // corner of each polygon after the right-hand reflection.
    for j in 0..N {
        let mut a = 1 + j;
        let mut b = 1 + (j + 1) % N;
        mesh.triangles.push([0, a, b]);
        for _ in 0..end - 2 {
            quad(&mut mesh, [a, a + N, b + N, b]);
            a += N;
            b += N;
        }
        mesh.triangles.push([a, count as u32 + 1, b]);
    }
    mesh
}
