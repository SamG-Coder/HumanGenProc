//! Implicit C2 surface from PSN511/model/axis.py. The three section
//! profiles follow the dens, neural arch and spinous process independently.

use crate::field_math::{cos, exp, pchip, pow, sin, tanh};

pub(super) const SHAPE: [usize; 3] = [317, 315, 214];
pub(super) const STEP: f64 = 0.198;
pub(super) const ORIGIN: [f64; 3] = [-31.3, -11.9, -15.4];

pub(super) struct Field {
    arch: Vec<[f32; 6]>,
    spine: Vec<[f32; 5]>,
    dens: Vec<[f32; 6]>,
}

// The original controls were stored as floats before the cubic fit.
// Fit in double precision, then round the profile back to a float.
fn profile<const K: usize, const N: usize>(rows: &[[f32; N]; K], x: f32) -> [f32; N] {
    let knots = rows.map(|row| f64::from(row[0]));
    let mut section = [0.; N];
    section[0] = x;
    for (i, value) in section.iter_mut().enumerate().skip(1) {
        let data = rows.map(|row| f64::from(row[i]));
        *value = pchip(&knots, &data, f64::from(x)) as f32;
    }
    section
}

// Width, anterior and posterior borders, exponent and lateral drift by z.
#[rustfmt::skip]
const DENS: [[f32; 6]; 17] = [
    [-12.,   9.38, -7.94,  9.98, 2.50, -0.12],
    [ -8.3, 10.18, -7.38, 10.73, 2.52, -0.12],
    [ -6.1,  9.49, -6.24, 10.80, 2.33, -0.09],
    [ -2.7,  8.84, -4.50, 10.58, 2.30, -0.04],
    [  1.6,  9.24, -3.29, 10.83, 2.39,  0.10],
    [  4.3,  9.66, -2.58, 11.12, 2.32,  0.08],
    [  6.7,  7.60, -1.01, 10.78, 2.22,  0.06],
    [  8.2,  5.43, -0.10, 10.44, 2.10,  0.06],
    [ 10.8,  4.48,  0.62, 10.32, 2.07,  0.10],
    [ 13.1,  4.60,  0.81, 10.38, 2.08,  0.12],
    [ 16.8,  5.08,  0.60, 10.90, 2.00,  0.11],
    [ 18.6,  5.17,  0.68, 11.02, 2.06,  0.07],
    [ 20.4,  4.90,  0.99, 10.96, 2.09, -0.04],
    [ 21.9,  4.23,  2.11, 10.48, 2.01, -0.14],
    [ 23.4,  2.71,  3.69,  9.28, 2.00, -0.24],
    [ 24.4,  1.49,  4.84,  7.96, 2.00, -0.34],
    [ 24.95, 0.12,  6.11,  6.39, 2.00, -0.40],
];

// Posterior offset, elevation, half depth and half height by |x|.
#[rustfmt::skip]
const ARCH: [[f32; 5]; 7] = [
    [ 0.0, 31.47,  0.55, 3.36, 5.85],
    [ 2.0, 30.92,  0.52, 3.30, 5.70],
    [ 6.6, 28.59,  0.64, 3.35, 5.36],
    [10.4, 25.92,  0.75, 3.87, 5.52],
    [13.9, 22.08, -0.41, 4.83, 6.11],
    [16.5, 19.28, -1.46, 4.31, 5.49],
    [18.6, 17.33, -2.41, 2.38, 3.55],
];

// Half width, lower and upper edges and drift along the blade by y.
#[rustfmt::skip]
const SPINE: [[f32; 5]; 8] = [
    [29.0,  6.78, -4.43,  5.18, -0.04],
    [32.0,  6.30, -5.02,  6.07, -0.05],
    [34.8,  5.50, -5.14,  5.97,  0.01],
    [38.1,  5.69, -4.62,  5.84,  0.22],
    [41.9,  6.56, -5.23,  3.42,  0.35],
    [44.5,  7.16, -6.74,  1.38,  0.31],
    [46.0,  7.05, -7.24, -0.01,  0.23],
    [47.75, 5.62, -6.46, -2.56,  0.14],
];

fn coordinates(axis: usize) -> impl Iterator<Item = f32> {
    // arange(dtype='f') takes its stride from the first two rounded values.
    let first = ORIGIN[axis] as f32;
    let step = (ORIGIN[axis] + STEP) as f32 - first;
    (0..SHAPE[axis]).map(move |i| first + i as f32 * step)
}

fn union(a: f32, b: f32, fillet: f64) -> f32 {
    a.min(b) - (fillet as f32 - (a - b).abs()).max(0.).powi(2) * (0.25 / fillet) as f32
}

fn meet(a: f32, b: f32, fillet: f64) -> f32 {
    -union(-a, -b, fillet)
}

fn g(x: f32) -> f32 {
    exp(-x * x)
}

fn egg(x: f32, y: f32, z: f32, rx: f32, ry: f32, rz: f32) -> f32 {
    (((x / rx).powi(2) + (y / ry).powi(2) + (z / rz).powi(2)).sqrt() - 1.) * rx.min(ry).min(rz)
}

fn oval(x: f32, y: f32, rx: f32, ry: f32, scale: f32, p: f64) -> f32 {
    let (a, b) = ((x / rx).abs(), (y / ry).abs());
    let length = if p == 2. {
        (a * a + b * b).sqrt()
    } else {
        pow(pow(a, p as f32) + pow(b, p as f32), (1. / p) as f32)
    };
    (length - 1.) * scale
}

impl Field {
    pub(super) fn new() -> Self {
        Self {
            arch: coordinates(0)
                .map(|x| {
                    let [_, center, offset, depth, height] = profile(&ARCH, x.abs());
                    [x, center, offset, depth, height, tanh(x * 0.43)]
                })
                .collect(),
            spine: coordinates(1).map(|y| profile(&SPINE, y)).collect(),
            dens: coordinates(2).map(|z| profile(&DENS, z)).collect(),
        }
    }

    /// Local millimetres relative to (0, 0, 1563). Negative inside.
    pub(super) fn sample(&self, [i, j, k]: [usize; 3]) -> f32 {
        let [x, center, offset, depth, height, side] = self.arch[i];
        let [y, rad, floor, roof, swing] = self.spine[j];
        let [z, width, front, back, p, drift] = self.dens[k];
        let mid = x - drift;
        let a = x.abs();
        let mut body = oval(
            mid,
            y - (front + back) * 0.5,
            width,
            (back - front) * 0.5,
            width * 0.88,
            f64::from(p),
        );
        body = meet(body, z - 24.88, 0.5);

        // Midline keel, longus colli fossae and saddle-shaped lower endplate.
        let v = y - front;
        body -= (2.43 * g((mid + 0.20) / 1.65) + 0.25 * g(mid / 3.25))
            * g((z + 1.3) / 7.5)
            * g(v / 4.14);
        body += 1.14 * g((mid.abs() - 4.73) / 2.14) * g((z + 1.) / 4.87) * g((v - 1.6) / 3.5);
        body += 0.40 * g(mid / 2.9) * g((y - back) / 1.8) * g((z + 1.) / 4.4);
        let border = oval(x + 0.12, y - 1.73, 9.55, 8.63, 9., 2.46);
        let base = -8.23 + 0.018 * x * x - 0.020 * (y - 2.2).powi(2) + 0.081 * (y - 2.2);
        let base =
            base - 0.39 * g((border + 0.47) / 0.58) - 0.10 * g(mid / 3.5) * g((y + 6.9) / 2.6);
        body = meet(body, base - z, 0.92);

        // Anterior oval and lower posterior groove of the dens.
        let f_a = oval(mid + 0.022 * (z - 16.9), z - 16.98, 4.13, 5.22, 4.22, 2.17);
        let plane_a =
            0.143 + 0.084 * mid.powi(2) + 0.037 * (z - 16.75).powi(2) - 0.024 * (z - 16.75);
        let pad = meet(f_a, plane_a - y, 0.57);
        body = union(body, meet(pad, y - 5., 1.4), 0.55);
        let f_p = oval(mid, z - 13.45, 3.70, 3.52, 3.65, 2.12);
        let plane_p = 9.61 - 0.090 * mid.powi(2) + 0.058 * (z - 13.45).powi(2);
        body = meet(body, -meet(f_p, plane_p - y, 0.66), 0.68);
        let alar = egg(
            mid.abs() - 5.21 + 0.43 * (z - 20.),
            y - 6.35 + 0.16 * side,
            z - 20.21 - 0.28 * side,
            1.02,
            2.49,
            2.55,
        );
        body = meet(body, -alar, 0.50);
        body -= 0.25
            * g((mid.abs() - 3.93 + 0.72 * (z - 22.)) / 1.46)
            * g((y - 4.23) / 1.36)
            * g((z - 22.) / 2.53);
        let pore = egg(
            mid + 0.38,
            y - 10.51,
            z + 0.54 - 0.1 * mid,
            1.34,
            1.47,
            0.78,
        );
        body = meet(body, -pore, 0.36);

        // Paired atlantoaxial articular plates and their supports.
        let u = a - 13.93 - 0.18 * side;
        let t = y - 7.97 + 0.18 * side;
        let mut r = oval(u - 0.18 * t, t, 7.66 + 0.06 * t, 8.65, 8., 2.18);
        r += 0.52 * g((u + 4.94) / 2.63) * g((t - 5.52) / 2.13);
        let crown = 7.64 - 0.116 * u - 0.0090 * u * u - 0.0132 * t * t - 0.022 * t + 0.045 * side;
        let plate = meet(z - crown, r, 0.66);
        let plate = meet(plate, 1.21 + 0.29 * u + 0.023 * t * t - z, 1.72);
        body = union(body, plate, 1.37);
        let buttress = egg(
            a - 10.72 - 0.43 * z,
            y - 6.35 - 0.15 * z,
            z - 1.32 + 0.054 * t,
            8.57,
            7.23,
            5.28,
        );
        body = union(body, buttress, 1.72);

        // Pars and inferior articular processes in the C3 facet plane.
        let l = a - 15. + 0.075 * side;
        let s = y - 16.50 + 0.09 * side;
        let h = z + 9.40;
        let tangent = 0.768221 * s - 0.640184 * h;
        let normal = 0.640184 * s + 0.768221 * h;
        let roi = oval(
            l - 0.057 * tangent,
            tangent,
            5.72 - 0.024 * tangent,
            6.33,
            5.82,
            2.20,
        );
        let lower = 0.012 * l * l + 0.008 * tangent * tangent + 0.012 * l;
        let pad = meet(roi + 0.035 * (normal - 1.2).powi(2), lower - normal, 0.68);
        let pad = meet(pad, normal - 7.31, 2.4);
        body = union(body, pad, 1.52);
        let bridge = egg(
            a - 14.64 - 0.028 * s,
            y - 14.24 + 0.56 * z,
            z + 0.68 + 0.23 * s,
            4.92,
            7.44,
            5.86,
        );
        body = union(body, bridge, 2.14);

        // Transverse processes, vertebral notches and oblique artery passage.
        let span = a - 20.;
        let anterior = egg(
            span,
            y - 3.56 - 0.31 * span,
            z + 2.71 + 0.46 * span,
            7.20,
            2.38,
            2.83,
        );
        let posterior = egg(
            span - 0.72,
            y - 12.16 + 0.34 * span,
            z + 2.55 + 0.37 * span,
            7.80,
            3.69,
            3.52,
        );
        let extremity = egg(
            a - 25.98 + 0.25 * (z + 5.26) - 0.17 * side,
            y - 9.19 - 0.15 * side,
            z + 5.32 + 0.17 * side,
            2.66,
            3.72,
            2.50,
        );
        for part in [posterior, anterior, extremity] {
            body = union(body, part, 1.44);
        }
        let upper_notch = egg(
            a - 14.32,
            y - 18.01,
            z - 7.24 - 0.11 * span,
            6.79,
            4.45,
            3.87,
        );
        let lower_notch = egg(
            a - 12.83,
            y - 9.82 - 0.033 * span,
            z + 7.85 + 0.125 * span,
            6.57,
            4.12,
            4.31,
        );
        body = meet(body, -upper_notch, 1.11);
        body = meet(body, -lower_notch, 0.89);
        let root_x = a - 20.27 + 0.09 * side;
        let root_z = z + 2.29;
        let dx = 0.769 * root_x - 0.639 * root_z - 0.014 * (root_z + 0.30 * root_x).powi(2);
        let dy = y - 7.41 - 0.13 * root_x - 0.085 * root_z + 0.09 * side;
        let passage = oval(dx, dy, 2.94 + 0.045 * side, 3.07 - 0.11 * side, 3., 2.);
        body = meet(body, -passage, 0.77);

        // Neural arch, crest and ligament attachment.
        let dorsal = y - center + 0.145 * (z - offset) - 0.12 * side;
        let lamina = oval(dorsal, z - offset + 0.094 * side, depth, height, 3.57, 2.34);
        let lamina = meet(lamina, a - 18.89, 2.21);
        body = union(body, lamina, 1.99);
        body -= 0.51 * g((z - 4.24) / 1.58) * g((a - 8.94) / 5.31) * g((dorsal - 2.6) / 1.86);
        body += 0.60 * g((z + 1.05) / 1.61) * g((a - 9.83) / 6.24) * g((dorsal - 3.4) / 2.11);

        // Flattened spinous process, fork and trough.
        let centerline = x - swing;
        let process = oval(
            centerline,
            z - (floor + roof) * 0.5,
            rad,
            (roof - floor) * 0.5,
            4.32,
            2.36,
        );
        let process = meet(process, 29. - y, 1.5);
        let process = meet(
            process,
            y - 47.54 - 0.34 * side + 0.075 * (centerline.abs() - 5.55).powi(2),
            1.86,
        );
        body = union(body, process, 2.02);
        body += 1.14
            * g((centerline.abs() - 5.50) / 2.27)
            * g((z - 0.87) / 2.13)
            * g((y - 38.37) / 5.15);
        body -= 1.02 * g(centerline / 1.30) * g((z - roof) / 1.43) * g((y - 36.90) / 4.93);
        let fork = oval(
            centerline - 0.15 * (z + 3.8),
            y - 49.13,
            4.34,
            6.35,
            4.25,
            2.22,
        );
        let trough = oval(
            centerline,
            z + 6.65 - 0.11 * (y - 37.52),
            3.34,
            4.58,
            3.94,
            2.,
        );
        body = meet(body, -meet(trough, 30. - y, 2.61), 1.);
        body = meet(body, -fork, 1.34);

        // Preserve smooth articular surfaces while adding the low relief.
        let mut soft = (-r + 1.7)
            .min(2. - (crown - z))
            .max((-roi + 1.33).min(1.55 - normal));
        soft = soft.max((-f_a + 1.2).min(1.83 - (y - plane_a)));
        soft = soft.max((-f_p + 1.5).min(1.5 - (plane_p - y)));
        let weight = 1. - 0.91 * soft.clamp(0., 1.);
        let mut relief =
            0.100 * cos(0.82 * x - 0.69 * y + 0.18 * z) * sin(0.43 * x + 1.33 * z + 0.57 * y);
        relief += 0.056 * sin(1.09 * x + 0.37 * z) * cos(1.63 * y - 0.36 * x + 0.08 * z);
        relief += 0.053 * cos(2.69 * x - 0.43 * y - 1.42 * z) * sin(2.44 * y + 0.24 * x + 0.59 * z);

        // Striations along the keel, lateral dens, broad spine and laminae.
        let fibrous = (g((y - front) / 3.1) * g((z + 2.) / 5.3))
            .max(g((y - 42.) / 6.83) * g((z + 1.) / 5.79))
            .max(g(alar / 1.19));
        relief += 0.157
            * fibrous
            * sin(3.61 * x + 0.18 * z + 0.74 * sin(0.64 * y + 0.29 * z))
            * sin(0.79 * y - 0.56 * z);
        let lines = 2.35 * z
            + 0.17 * a
            + 0.20 * y
            + 0.72 * cos(0.41 * x + 0.14 * y)
            + 0.032 * (a - 9.21).powi(2);
        relief += 0.088 * g((dorsal - 3.71) / 1.55) * g((a - 9.67) / 5.43) * cos(lines);

        // Blend the support below the facet and form a thin peripheral crest.
        body = meet(body, -meet(r - 0.14, crown - z, 0.31), 0.11);
        body -= 0.136 * g((r + 0.61) / 0.42) * g((crown - z) / 0.77);
        body -= 0.117 * g((roi + 0.48) / 0.49) * g((lower - normal) / 0.62);
        body + weight * relief
    }
}
