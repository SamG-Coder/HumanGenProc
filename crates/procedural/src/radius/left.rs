//! PSN 511 left radius from model/LR.py. Dimensions in millimetres.

use super::{PI, g, peak};

// Height, absolute transverse centre, AP centre and both section radii.
const N: usize = 96;
const STATIONS: [[f64; 5]; 38] = [
    [1093.0, 222.0, 11.0, 11.36, 11.1],
    [1091.0, 222.0, 11.0, 11.47, 11.3],
    [1087.0, 222.0, 11.0, 11.48, 11.3],
    [1085.0, 222.0, 11.0, 11.25, 11.1],
    [1084.0, 222.15, 10.9, 10.15, 9.8],
    [1082.0, 222.5, 10.8, 8.15, 8.1],
    [1078.0, 223.0, 10.6, 7.65, 7.3],
    [1074.0, 223.4, 10.0, 7.35, 7.2],
    [1070.0, 224.0, 9.2, 7.65, 7.4],
    [1066.0, 224.7, 8.6, 8.1, 7.8],
    [1062.0, 225.3, 8.0, 8.65, 8.1],
    [1058.0, 226.0, 7.6, 8.85, 8.3],
    [1054.0, 226.7, 7.0, 8.6, 8.4],
    [1050.0, 227.6, 6.6, 8.4, 8.3],
    [1045.0, 228.8, 6.1, 8.0, 8.1],
    [1040.0, 230.0, 5.5, 7.7, 7.9],
    [1030.0, 232.6, 4.2, 7.6, 7.6],
    [1016.0, 236.0, 2.8, 7.55, 7.45],
    [1000.0, 239.5, 1.6, 7.6, 7.25],
    [985.0, 242.7, 0.5, 7.8, 7.1],
    [972.0, 245.0, -0.8, 7.9, 7.0],
    [960.0, 246.7, -2.2, 8.1, 7.0],
    [946.0, 248.4, -3.8, 8.5, 6.95],
    [930.0, 249.7, -5.5, 8.8, 7.05],
    [915.0, 250.5, -7.1, 9.15, 7.35],
    [901.0, 251.0, -8.6, 9.5, 7.5],
    [893.0, 251.3, -9.0, 10.5, 7.8],
    [884.0, 251.55, -9.4, 11.45, 8.4],
    [879.0, 251.7, -9.6, 12.3, 9.0],
    [875.0, 251.8, -9.9, 13.1, 9.8],
    [871.0, 251.9, -10.0, 14.6, 10.8],
    [868.0, 252.0, -10.0, 15.5, 11.4],
    [865.0, 252.0, -10.0, 16.2, 11.8],
    [862.0, 252.0, -10.0, 16.65, 12.0],
    [859.0, 252.0, -10.0, 16.85, 12.25],
    [857.0, 252.0, -10.0, 16.8, 12.4],
    [855.4, 252.0, -10.0, 16.58, 12.35],
    [854.3, 252.0, -10.0, 16.25, 11.95],
];

fn section([z, cx, cy, rx, ry]: [f64; 5], t: f64) -> [f64; 3] {
    let p = |a, w| peak(t, a, w);
    let b = g(z - 973., 88.).powf(1.3);

    // twisting interosseous crest, anterior and posterior borders
    let angle = PI + 0.13 * ((z - 975.0) / 38.0).sin();

    // Broader lateral plane, crisp triangular cross section turning down to the carpus.
    let mut h = b
        * (2.82 * p(angle, 0.149)
            + 0.68 * p(angle, 0.43)
            + 1.25 * p(-0.95, 0.32)
            + 1.13 * p(1.01, 0.29)
            - 1.43 * p(-2.04, 0.65)
            - 1.24 * p(2.12, 0.66)
            - 0.43 * p(-0.1, 0.61));
    h += g(z - 977.0, 46.0) * (0.34 * p(-1.46, 0.12) - 0.48 * p(-1.7, 0.37) + 0.32 * p(1.51, 0.18));

    // Bicipital tuberosity, its rough posterior lip, anteromedial bursal flattening
    h += g(z - 1059.0, 10.5)
        * (2.9 * p(3.12, 0.53) + 1.08 * p(2.97, 0.19) + 0.63 * p(-2.82, 0.28)
            - 0.75 * p(-2.4, 0.23));
    h += 0.62 * g(z - 1063.0, 4.0) * p(-2.91, 0.36);
    h += g(z - 1086.0, 1.12) * (0.51 * p(-0.3, 1.3) + 0.24 * (3.0 * t).sin())
        + 0.22 * g(z - 1092.5, 0.86) * p(-0.33, 1.3);
    h -= g(z - 1081.0, 1.7) * 0.52;

    // Proximal oblique line and pronator teres insertion
    h += g(z - 1032.0, 24.0) * 1.02 * p(-1.88 - (z - 1032.0) * 0.036, 0.22);
    h += 1.33 * g(z - 983.0, 16.0) * p(0.04, 0.44) + 0.38 * g(z - 979.0, 10.0) * p(-0.31, 0.1);
    h -= 0.94 * g(z - 899.0, 21.0) * p(-1.68, 0.65);
    h += 0.76 * g(z - 884.0, 19.0) * p(-0.81, 0.235);
    h += 0.62 * g(z - 877.0, 12.0) * (p(2.52, 0.21) + p(-2.68, 0.18));

    // Brachioradialis insertion and the suprastyloid ridge
    h += g(z - 866.0, 9.0) * (0.82 * p(-0.28, 0.17) + 0.27 * p(-0.65, 0.13) - 0.85 * p(0.05, 0.14));

    // Paired dorsal ridges around the extensor tendons
    let u = (z - 862.0) * 0.016;
    h += g(z - 862.0, 12.0)
        * (3.96 * p(1.36 + u, 0.14) - 1.43 * p(1.6 + u, 0.1) - 1.21 * p(1.06 + u, 0.2)
            + 1.14 * p(0.72 + u, 0.112)
            - 0.79 * p(0.32, 0.127)
            + 0.76 * p(0.125, 0.12)
            - 0.81 * p(1.94, 0.25)
            + 0.97 * p(2.26, 0.15));
    h += g(z - 863.0, 8.0) * (1.08 * p(-1.78, 0.49) - 0.86 * p(-1.18, 0.4) + 0.46 * p(-1.9, 0.16));
    h += g(z - 870.0, 8.0) * 0.45 * p(-1.42, 0.14);

    // Nonuniform insertion ridges within existing prominences, away from facets
    h += (0.2 * (27.0 * t + 0.35 * z).sin()
        + 0.11 * (38.0 * t - 0.4 * z).sin()
        + 0.12 * (17.0 * t - 0.78 * z).cos())
        * (g(z - 1059.0, 9.0) * p(3.0, 0.46)
            + 0.71 * g(z - 982.0, 12.0) * p(0.09, 0.52)
            + 0.75 * g(z - 863.0, 7.0) * p(-1.55, 1.4));

    // Deltoid profile of the bicipital footprint wraps from medial to posterior.
    h += g(z - 1059.0, 8.5) * (0.54 * p(3.42, 0.14) + 0.26 * p(2.68, 0.19) - 0.27 * p(3.16, 0.14));
    h += g(z - 1059.0, 7.4)
        * p(3.08, 0.56)
        * (0.28 * (19.0 * t - 0.6 * z).cos() * (1.94 * z).cos()
            + 0.18 * (32.0 * t - 1.4 * z).sin());
    h += g(z - 995.0, 34.0) * 0.17 * (32.0 * t + z * 0.07).cos() * p(-1.1, 0.62);
    h += 0.45 * g(z - 856.9, 1.38) * p(-1.32, 1.6) + 0.46 * g(z - 858.9, 1.94) * p(1.52, 0.79);
    h += 0.56 * g(z - 876.0, 13.0) * p(1.43 + u, 0.18);
    let mut x = cx + (rx + h) * t.cos();
    let y = cy + (ry + h) * t.sin();
    if t.cos() < 0. {
        // Concave ulnar notch, with rounded margins.
        let w = ((876. - z) / 9.).clamp(0., 1.);
        let q = 2. * ((t - PI) / 2.).sin() / 0.728;
        x += w * (-q.powi(6)).exp() * (237.67 - 0.047 * (y + 10.).powi(2) - x);
    }
    let border = -6.35 * p(-0.15, 0.43) - 1.65 * t.cos() + 1.28 * t.sin() - 0.58 * p(-1.45, 0.45);
    [
        x,
        y,
        z + border * ((874. - z) / 19.).clamp(0., 1.).powf(1.7),
    ]
}

pub(super) fn build() -> crate::Surface {
    let angles: [_; N] = std::array::from_fn(|i| (i * 2) as f64 * PI / N as f64);
    let mut hull = Vec::new();

    // Fovea and articular rim.
    for (r, h) in [
        (1.4, 1092.03),
        (4., 1092.3),
        (6.8, 1092.96),
        (8.8, 1093.82),
        (9.9, 1094.25),
        (10.9, 1094.05),
    ] {
        hull.extend(angles.map(|t| {
            [
                222. + r * t.cos(),
                11. + 0.97 * r * t.sin(),
                h + 0.38 * r / 11. * (t + 0.5).cos()
                    + 0.18 * (r / 11.).powi(3) * (2. * t - 0.45).sin(),
            ]
        }));
    }

    // Increase density at the attachment ridges. Keep the designed stations.
    for pair in STATIONS.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let pitch = if (880.0..=1040.0).contains(&a[0]) {
            3.0
        } else {
            1.21
        };
        let n = ((a[0] - b[0]) / pitch).round_ties_even().max(1.) as usize;
        for j in 0..n {
            let row = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * j as f64 / n as f64);
            hull.extend(angles.map(|t| section(row, t)));
        }
    }
    let rim = angles.map(|t| section(STATIONS[STATIONS.len() - 1], t));
    hull.extend(rim);

    // Paired scaphoid and lunate fossae separated by the sagittal ridge.
    for r in [
        0.958, 0.875, 0.76, 0.62, 0.5, 0.38, 0.31, 0.255, 0.207, 0.165, 0.13, 0.099, 0.07, 0.04,
        0.018,
    ] {
        for ([x, y, _], t) in rim.into_iter().zip(angles) {
            let a = (x - 252.) * r;
            let b = (y + 10.) * r;
            let z = 853.5 - 0.108 * a
                + 0.10 * b
                + 2.56 * (g(a - 5.9, 5.7) + 0.88 * g(a + 8.4, 5.4)) * g(b, 8.7)
                - 1.06 * g(a + 1.6 - 0.119 * b, 1.26) * g(b, 10.)
                - 6.35 * peak(t, -0.15, 0.43) * r.powi(9);
            hull.push([252. + a, -10. + b, z]);
        }
    }
    hull.extend([[222., 11., 1092.], [252., -10., 854.3658871382999]]);
    super::subdivision::surface(hull, N)
}
