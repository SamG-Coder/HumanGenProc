//! PSN 511 right radius from model/RR.py. Dimensions in millimetres.

use super::{PI, g, peak};

pub(super) const N: usize = 112;
// Height, absolute transverse centre, AP centre and both section radii.
const STATIONS: [[f64; 5]; 28] = [
    [1094.0, 222.0, 12.0, 10.0, 10.0],
    [1093.0, 222.0, 12.0, 11.0, 10.9],
    [1090.0, 222.0, 12.0, 11.2, 11.0],
    [1086.0, 222.0, 12.0, 11.0, 10.6],
    [1084.0, 222.1, 12.0, 10.5, 10.1],
    [1082.0, 222.3, 12.0, 9.0, 8.8],
    [1078.0, 222.9, 11.9, 7.35, 7.4],
    [1072.0, 223.1, 11.3, 7.1, 7.1],
    [1067.0, 222.7, 10.4, 7.9, 7.8],
    [1061.0, 222.8, 9.5, 8.3, 8.3],
    [1054.0, 223.5, 8.4, 8.5, 8.5],
    [1048.0, 224.7, 7.7, 7.8, 8.0],
    [1037.0, 227.6, 6.8, 7.2, 7.3],
    [1022.0, 231.0, 6.0, 7.1, 7.1],
    [1000.0, 236.6, 4.0, 7.45, 7.4],
    [979.0, 242.3, 2.3, 7.9, 7.35],
    [962.0, 246.6, 0.7, 8.3, 7.3],
    [946.0, 249.3, -1.1, 8.1, 7.1],
    [925.0, 250.6, -3.9, 8.35, 7.1],
    [909.0, 250.7, -6.1, 8.6, 7.4],
    [896.0, 250.9, -7.8, 9.35, 8.2],
    [886.0, 251.4, -8.7, 10.55, 9.05],
    [877.0, 252.0, -9.4, 12.4, 10.8],
    [870.0, 252.4, -9.8, 14.6, 12.0],
    [864.0, 252.7, -10.0, 16.1, 12.65],
    [858.0, 253.0, -10.0, 16.85, 12.95],
    [855.0, 253.3, -10.0, 16.8, 12.7],
    [852.0, 253.4, -10.0, 16.3, 12.4],
];

fn section([mut z, cx, cy, mut w, d]: [f64; 5], t: f64) -> [f64; 3] {
    let az = |a, r| peak(t, a, r);
    // Gently dished radial head and circumferential lip.
    if z > 1080. {
        z += 0.42 * (t - 0.3).cos() * g(z - 1093., 4.);
        w -= 0.45 * g(z - 1085., 3.) * az(0., 1.);
    }
    let height = |a, r| g(z - a, r);
    let mut r = 0.;

    // Peripheral head lip and neck undercut
    r += 0.42 * height(1092.5, 1.15) * az(0.34, 1.6)
        + height(1085.3, 1.25) * (0.36 + 0.17 * (3.0 * t + 0.3).sin())
        - 0.55 * height(1081.3, 1.9);
    r -= 0.32 * height(1090.0, 1.7) * az(0.8, 1.3);
    r += height(1085.8, 1.65)
        * (0.54 * az(-1.48, 0.87) + 0.22 * az(1.68, 0.72) + 0.16 * (5.0 * t + 0.5).sin());
    r += height(1081.0, 4.0)
        * (0.21 * (6.0 * t + 0.02 * z).cos()
            + 0.17 * (9.0 * t - 0.07 * z).sin()
            + 0.11 * (16.0 * t - 0.4 * z).cos());
    r += height(1088.0, 4.1) * (0.29 * (2.0 * t + 0.55).cos() + 0.19 * (3.0 * t + 0.35).cos());
    r += height(1071.0, 6.0)
        * (0.54 * az(1.45, 0.38) - 0.31 * az(0.57, 0.55) + 0.51 * az(-1.98, 0.46));

    // Oval roughened oblique biceps attachment, bordered by the bicipitoradial bursa
    let a = 3.1 - 0.021 * (z - 1059.0);
    r += height(1059.0, 8.45)
        * (3.26 * az(a, 0.59) + 1.12 * az(a - 0.21, 0.24) + 0.63 * az(a + 0.44, 0.17)
            - 0.75 * az(a + 0.66, 0.25));
    r += height(1059.0, 7.8)
        * (0.63 * az(3.51, 0.135) + 0.44 * az(2.71, 0.15) - 0.43 * az(3.08, 0.24));
    r += height(1058.0, 7.6)
        * az(a, 0.56)
        * (0.21 * (22.0 * t + 0.72 * z).sin()
            + 0.23 * (16.0 * t - 1.48 * z).cos()
            + 0.19 * (32.0 * t + 0.43 * z).sin() * (1.78 * z).cos());

    // Curved interosseous border with diverging distal lips around pronator quadratus
    let h = height(976.0, 78.0);
    let b = PI + 0.17 * ((z - 971.0) / 42.0).sin();
    r += h
        * (2.5 * az(b, 0.153) + 0.88 * az(b, 0.41)
            - 1.15 * az(-2.05, 0.62)
            - 1.04 * az(2.0, 0.68)
            - 0.49 * az(0.0, 0.71));
    r += h * (1.14 * az(0.99, 0.34) + 1.14 * az(-0.97, 0.28) - 0.42 * az(-1.59, 0.38));
    r += height(1026.0, 28.0) * 1.06 * az(-1.91 - (z - 1032.0) * 0.045, 0.23);
    r += height(975.0, 16.0)
        * az(0.12, 0.53)
        * (1.24 + 0.2 * (19.0 * t + 0.18 * z).cos() + 0.14 * (22.0 * t - 0.61 * z).cos());
    r += height(980.0, 51.0)
        * (0.16 * (30.0 * t + 0.04 * z).cos() * az(-1.17, 0.67) + 0.23 * az(1.47, 0.12));
    r += height(887.0, 19.0)
        * (0.73 * az(2.57, 0.19) + 0.68 * az(-2.75, 0.18) + 0.86 * az(-0.73, 0.21)
            - 1.42 * az(-1.72, 0.64));

    // Lister tubercle and dorsal extensor channels wrap across the metaphysis
    let u = 0.015 * (z - 862.0);
    r += height(864.0, 11.0)
        * (4.6 * az(1.38 + u, 0.128) - 1.44 * az(1.61 + u, 0.126) - 1.31 * az(1.09 + u, 0.197)
            + 1.13 * az(0.74 + u, 0.144));
    r += height(865.0, 12.0)
        * (0.96 * az(0.12, 0.12) - 1.12 * az(0.37, 0.15) + 0.82 * az(-0.22, 0.17)
            - 0.95 * az(1.96, 0.24)
            + 1.13 * az(2.29, 0.142));
    r += height(863.0, 8.0)
        * (0.87 * az(-1.79, 0.49) - 0.68 * az(-1.12, 0.45) + 0.43 * az(-1.86, 0.16));
    r += height(858.0, 2.3) * (0.61 * az(-1.32, 1.62) + 0.49 * az(1.59, 1.21));
    r += height(876.0, 10.0)
        * (0.56 * az(1.62, 0.12) + 0.52 * az(-1.19, 0.14) - 0.65 * az(-1.48, 0.22));
    r += height(858.0, 1.44) * (0.39 * (10.0 * t).cos() * az(-1.08, 1.61) + 0.51 * az(1.39, 0.32));
    r += height(864.0, 7.0)
        * (0.19 * (26.0 * t + 0.21 * z).cos() + 0.13 * (35.0 * t - 0.48 * z).sin())
        * az(-1.1, 1.37);
    let mut x = cx + (w + r) * t.cos();
    let y = cy + (d + r) * t.sin();
    // Sigmoid notch and ulnar bearing.
    if z < 878. && t.cos() < 0. {
        let dy = y + 10.;
        x += super::smooth((878. - z) / 12.) * 5.25 * g(dy, 6.95) * t.cos().powi(2);
        x = x.max(228. + (10.5_f64.powi(2) - dy.powi(2)).max(0.).sqrt());
    }
    if z < 871. {
        let f = ((871. - z) / 19.).powf(1.6);
        z += f * (1.6 - 6.5 * az(-0.14, 0.53) + 0.78 * t.sin() - 0.86 * az(-1.65, 0.49));
    }
    [-x, y, z]
}

// The uncapped loft has 112 samples per ring and therefore reaches all
// four cardinal extrema. Interpolate the centre and radii directly.
fn station(i: usize, u: f64) -> [f64; 5] {
    let a = STATIONS[i];
    let b = STATIONS[i + 1];
    let dz = a[0] - b[0];
    std::array::from_fn(|k| {
        let secant = |j: usize| {
            let p = STATIONS[j];
            let q = STATIONS[j + 1];
            (q[k] - p[k]) / (p[0] - q[0])
        };
        let slope = |j: usize| {
            if j == 0 {
                return secant(0);
            }
            if j == STATIONS.len() - 1 {
                return secant(j - 1);
            }
            let l = secant(j - 1);
            let r = secant(j);
            if l * r <= 0. {
                return 0.;
            }
            let before = STATIONS[j - 1][0] - STATIONS[j][0];
            let after = STATIONS[j][0] - STATIONS[j + 1][0];
            let w = 2. * after + before;
            let v = after + 2. * before;
            (w + v) * l * r / (w * r + v * l)
        };
        a[k] + (b[k] - a[k]) * super::smooth(u)
            + dz * u * (1. - u) * ((1. - u) * slope(i) - u * slope(i + 1))
    })
}

fn facet(x: f64, y: f64) -> f64 {
    853.1 + 2.22 * g(x - 260., 6.9) * g(y + 10., 8.) + 1.78 * g(x - 246., 5.9) * g(y + 10., 7.)
        - 0.81 * g(x - 252. + 0.1 * (y + 10.), 1.42)
        + 0.075 * (y + 10.)
}

fn seat([x, y, z]: [f64; 3]) -> [f32; 3] {
    // Tilt the proximal articular rim into the capitellum and seat the head.
    let t = (y - 12.).atan2(-222. - x);
    let lip = g(z - 1093., 3.7)
        * (((x + 222.).powi(2) + (y - 12.).powi(2)) / 100.).min(1.)
        * (0.43 * (2. * t + 0.56).sin() + 0.21 * (3. * t + 0.1).cos() + 0.19 * t.sin());
    super::canonical(
        [x, y, z + 1.43 * super::smooth((z - 1020.) / 56.) + lip],
        false,
    )
}

pub(super) fn build() -> crate::Surface {
    let angles: [_; N] = std::array::from_fn(|k| 2. * PI * k as f64 / N as f64);
    let mut vertices = vec![seat([-222., 12., 1091.55])];
    for j in 1..10 {
        let u = j as f64 / 10.;
        vertices.extend(angles.map(|t| {
            seat([
                -222. - 10. * u * t.cos(),
                12. + 10. * u * t.sin(),
                1091.55 + 2.45 * u * u + 0.395 * u * (t - 0.3).cos(),
            ])
        }));
    }
    for i in 0..STATIONS.len() - 1 {
        for j in 0..10 {
            let row = station(i, j as f64 / 10.);
            vertices.extend(angles.map(|t| seat(section(row, t))));
        }
    }
    let rim = angles.map(|t| section(STATIONS[STATIONS.len() - 1], t));
    vertices.extend(rim.map(seat));
    for j in 1..23 {
        let u = 1. - j as f64 / 23.;
        for [rx, ry, rz] in rim {
            let x = 253.4 + u * (-rx - 253.4);
            let y = -10. + u * (ry + 10.);
            vertices.push(seat([
                -x,
                y,
                facet(x, y) + (rz - facet(-rx, ry)) * u.powi(4),
            ]));
        }
    }

    // Winding after recalculating normals on the right side.
    let pole = vertices.len() as u32;
    let n = N as u32;
    vertices.push(seat([-253.4, -10., facet(253.4, -10.)]));
    let mut triangles = Vec::with_capacity(2 * vertices.len() - 4);
    for i in 0..n {
        triangles.push([0, 1 + (i + 1) % n, 1 + i]);
    }
    for i in 1..pole - n {
        let j = if i % n == 0 { i + 1 - n } else { i + 1 };
        triangles.extend([[i, j, j + n], [i, j + n, i + n]]);
    }
    for i in 0..n {
        triangles.push([pole - n + i, pole - n + (i + 1) % n, pole]);
    }
    crate::Surface {
        vertices,
        triangles,
    }
}
