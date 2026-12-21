//! Dimensions of the two hemiarches in millimetres, measured along the
//! contact line (distal), towards the tongue (lingual) and along the tooth.
use super::Tooth;
use crate::sampling::Rng;
use glam::{DVec2, DVec3};

// Crown and neck diameters, angle in degrees, inset from contact line,
// cervical height, tip guide (distal, lingual, absolute height).
#[rustfmt::skip]
const UPPER: [[f64;10];8] = [
    [8.55, 7.00, 6.40, 6.15,  7., 1.95,1544.80,  0.05,-1.96,1535.16],
    [6.66, 6.35, 4.90, 5.58, 23., 1.53,1544.58,  0.07,-1.63,1535.68],
    [7.55, 8.02, 5.30, 7.04, 46., 1.32,1545.22, -0.46,-1.81,1535.58],
    [7.02, 9.18, 5.21, 7.89, 63.,  0.67,1544.57,  0.32,-2.80,1535.85],
    [6.86, 9.10, 5.13, 7.92, 73.,  0.62,1544.31, -0.22,-2.66,1536.09],
    [10.4,11.27, 7.96, 9.66, 80.,  0.59,1544.09,-2.53, 2.75,1536.10],
    [9.90,10.74, 7.50, 9.03, 85.,  0.43,1544.90,-2.28, 2.48,1536.91],
    [9.25,10.18, 7.04, 8.60, 88.,  0.27,1545.75,-1.98, 2.12,1538.05],
];
#[rustfmt::skip]
const LOWER: [[f64;10];8] = [
    [5.19, 5.89, 3.49, 5.24,  5.,  0.73,1528.10,  0.06,-0.25,1536.91],
    [5.67, 6.19, 3.91, 5.46, 17.,  0.74,1527.95,  0.03,-0.36,1536.83],
    [6.67, 7.26, 4.72, 6.29, 36.,  0.79,1527.32, -0.52,-0.92,1536.89],
    [6.78, 7.73, 4.97, 6.72, 55.,  0.45,1528.17, -0.39,-1.20,1536.53],
    [6.89, 8.18, 5.15, 7.05, 69.,  0.42,1528.55, -0.34,-1.61,1536.62],
    [10.98,10.3, 8.76, 8.64, 78.,  0.50,1529.15,-2.86,-2.38,1536.91],
    [10.24,9.93, 8.06, 8.27, 84.,  0.50,1530.14,-2.41,-2.22,1537.81],
    [9.80, 9.79, 7.84, 8.09, 87.,  0.50,1531.32,-2.32,-2.04,1538.90],
];

// Local root offsets and lengths. The upper first premolar has two roots,
// the upper molars have three and the lower molars have two.
#[rustfmt::skip]
const UPPER_ROOTS: [&[[f64;3]];8] = [
    &[[0.46,1.17,13.62]],
    &[[1.02,0.72,13.96]],
    &[[1.16,0.19,16.65]],
    &[[0.86,-3.,13.67],[0.76,2.93,13.29]],
    &[[0.69,0.13,14.20]],
    &[[-2.67,-3.52,13.43],[3.09,-2.96,12.26],[-0.17,4.57,13.80]],
    &[[-2.04,-3.16,12.69],[3.21,-2.21,12.01],[0.64,3.53,13.10]],
    &[[-1.39,-1.91,11.18],[2.87,-1.37,10.40],[1.43,2.60,11.67]],
];
#[rustfmt::skip]
const LOWER_ROOTS: [&[[f64;3]];8] = [
    &[[0.41,0.34,12.36]],
    &[[0.63,0.33,13.31]],
    &[[0.88,0.38,15.60]],
    &[[0.53,-0.24,13.83]],
    &[[0.60,-0.30,14.16]],
    &[[-2.87,-0.36,13.67],[3.52,-0.53,12.62]],
    &[[-2.07,-0.36,12.93],[3.27,-0.18,12.02]],
    &[[-1.27,-0.15,11.90],[2.86,0.22,11.37]],
];

pub(super) struct Contact {
    pub origin: DVec3,
    pub normal: DVec2,
    pub direction: f64,
}

fn round6(p: DVec3) -> DVec3 {
    p.map(|v| (v * 1e6).round_ties_even() / 1e6)
}

impl Tooth {
    pub(super) fn layout(number: usize) -> Self {
        let upper = number <= 16;
        let side = if (9..=24).contains(&number) { 1. } else { -1. };
        let arch_number = if upper { number } else { 33 - number };
        let class = if arch_number > 8 {
            arch_number - 8
        } else {
            9 - arch_number
        };
        let rows = if upper { UPPER } else { LOWER };
        let contacts_z = if upper {
            [
                1537.00, 1537.44, 1538.24, 1538.64, 1538.84, 1539.04, 1539.39, 1540.47,
            ]
        } else {
            [
                1535.41, 1535.20, 1534.77, 1534.07, 1534.28, 1534.70, 1535.05, 1536.10,
            ]
        };
        let mut start = DVec2::new(0., if upper { -100.6 } else { -97.8 });
        for row in &rows[..class - 1] {
            start += DVec2::from_angle(row[4].to_radians()) * row[0];
        }
        let [w, d, nw, nd, angle, inset, z, tx, ty, tz] = rows[class - 1];
        let angle = angle.to_radians();
        let direction = DVec2::from_angle(angle);
        let end = start + direction * w;
        let mut contacts = Vec::with_capacity(2);
        for (k, origin, direction) in [(class - 1, start, -1.), (class, end, 1.)] {
            if k == 8 {
                continue;
            }
            let turn = if k == 0 {
                0.
            } else {
                (rows[k - 1][4] + rows[k][4]) * 0.5
            };
            contacts.push(Contact {
                origin: origin.extend(contacts_z[k]),
                normal: DVec2::from_angle(turn.to_radians()),
                direction,
            });
        }

        // The guide file was rounded before generating the local fields.
        // Build all guide points before rounding the centre and frame.
        let mut rng = Rng::seed(511000 + number as u64);
        let mut jitter = |radius: f64| -radius + 2. * radius * rng.random();
        let (sin, cos) = (angle + jitter(1.48).to_radians()).sin_cos();
        let tangent = DVec3::new(side * cos, sin, 0.);
        let lingual = DVec3::new(-side * sin, cos, 0.);
        let crown = if upper { -1. } else { 1. };
        let mid = start + direction * w * 0.5 + direction.perp() * inset;
        let center = DVec3::new(
            side * mid.x + jitter(1.) * 0.055,
            mid.y + jitter(1.) * 0.085,
            z + jitter(1.) * 0.13,
        );
        let [width, depth, nw, nd] = [w, d, nw, nd].map(|size| {
            (size * (0.991 + (1.009 - 0.991) * rng.random()) * 1e5).round_ties_even() / 1e5
        });
        let mut jitter = |radius: f64| -radius + 2. * radius * rng.random();
        let guide = |u: f64, v: f64, h: f64| {
            let p = round6(center + u * tangent + v * lingual + h * DVec3::Z) - round6(center);
            DVec3::new(round6(tangent).dot(p), round6(lingual).dot(p), crown * p.z)
        };
        let roots = if upper { UPPER_ROOTS } else { LOWER_ROOTS };
        let apices = roots[class - 1]
            .iter()
            .map(|&[x, y, length]| {
                guide(
                    x + jitter(0.21),
                    y + jitter(0.20),
                    -crown * (length + jitter(0.31)),
                )
            })
            .collect();
        let tip = guide(tx, ty, tz - center.z + jitter(0.085));
        let mut noise = Rng::seed(511400 + number as u64);
        Self {
            class,
            upper,
            side,
            width,
            depth,
            a: nw * 0.5,
            b: nd * 0.5,
            tangent: round6(tangent),
            lingual: round6(lingual),
            crown,
            center: round6(center),
            apices,
            tip,
            contacts,
            noise: std::array::from_fn(|_| -1. + 2. * noise.random()),
            relief: match arch_number {
                1 => 0.157,
                2 => 0.315,
                3 => 0.112,
                4 => 0.032,
                5 => 0.108,
                12 => 0.121,
                13 => 0.012,
                14 => 0.226,
                15 => 0.27,
                16 => 0.106,
                _ => 0.,
            },
        }
    }
}
