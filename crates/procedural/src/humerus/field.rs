//! Section-based shaft and implicit articular ends. All operations use
//! the study grid's f32 precision after interpolating the profiles.

use super::profile;
use crate::field_math::{atan2, cos, exp, pchip, sin};

pub(super) const SHAPE: [usize; 3] = [162, 128, 523];
pub(super) const ORIGIN: [f64; 3] = [140., -37., 1085.];
pub(super) const STEP: f64 = 0.68;

fn grid(axis: usize, i: usize) -> f32 {
    (ORIGIN[axis] + STEP * i as f64) as f32
}

// Centre, radii, signed blend width (negative for cuts), lateral tilt.
pub(super) struct Oval(pub [f32; 3], pub [f32; 3], pub f32, pub f32);

#[inline]
fn join(field: f32, part: f32, width: f32) -> f32 {
    let k = width.abs();
    let a = if width < 0. { -field } else { field };
    let overlap = (k - (a - part).abs()).max(0.);
    let union = a.min(part) - overlap * overlap / (4. * k);
    if width < 0. { -union } else { union }
}

impl Oval {
    #[inline]
    fn blend(&self, field: f32, x: f32, y: f32, z: f32) -> f32 {
        let Self([i, j, l], [r, s, t], width, tilt) = *self;
        let u = (x - i - tilt * (z - l)) / r;
        let v = (y - j) / s;
        let w = (z - l) / t;
        let d = ((u * u + v * v + w * w).sqrt() - 1.) * r.min(s).min(t);
        join(field, d, width)
    }
}

#[inline]
fn g(x: f32) -> f32 {
    exp(-x * x)
}

struct Station {
    profile: [f32; 4],
    weights: [f32; 9],
}

impl Station {
    fn new(right: bool, z: f32) -> Self {
        let profile = profile::SECTIONS[right as usize]
            .map(|a| pchip(&profile::STATIONS, &a, f64::from(z)) as f32);
        let weights = [
            (1225., 105.),
            (1240., 54.),
            (1320., 64.),
            (1279., 29.),
            (1279., 28.),
            (1281., 34.),
            (1151., 41.),
            (1144., 32.),
            (1260., 126.),
        ]
        .map(|(c, w)| g((z - c) / w));
        Self { profile, weights }
    }

    fn shaft(&self, right: bool, x: f32, y: f32, z: f32) -> f32 {
        let [cx, cy, w, d] = self.profile;
        let u = (x - cx) / w;
        let v = (y - cy) / d;
        let mut f = ((u * u + v * v).sqrt() - 1.) * w.min(d);
        let a = atan2(v, u);
        let ridge = |angle: f32, width: f32| g(sin((a - angle) * 0.5) * 2. / width);
        let [a0, a1, a2, a3, a4, a5, a6, a7, a8] = self.weights;
        let (scale, bias, rate, origin, angle, slope, groove) = if right {
            (1.14, 0.48, 0.019, 1258., -0.05, 0.014, 1.85)
        } else {
            (1.05, 0.55, 0.022, 1257., 0.02, 0.013, 1.72)
        };
        f += scale * cos(3. * a - bias - rate * (z - 1230.)) * a0;
        f -= 0.76 * ridge(2.88 - 0.008 * (z - 1240.), 0.22) * a1;
        f -= 1.45 * ridge(-1.19 + 0.004 * (z - 1310.), 0.23) * a2;
        f -= 1.95 * ridge(angle + slope * (z - origin), 0.22) * a3;
        f -= 2.35 * ridge(angle - 0.015 * (z - origin), 0.215) * a4;
        f += groove * ridge(0.99 + 0.032 * (z - 1275.), 0.4) * a5;
        f -= 2.55 * ridge(0.06 + 0.004 * (z - 1150.), 0.22) * a6 + 2.2 * ridge(3.02, 0.24) * a7;
        f -= 0.17 * sin(7. * a + 0.12 * z) * cos(0.24 * z + 1.4 * a) * a8;
        f.max(1113. - z).max(z - 1417.)
    }
}

pub(super) struct Field {
    right: bool,
    slices: Vec<Station>,
    lip: [f32; SHAPE[0]],
}

impl Field {
    pub(super) fn new(right: bool) -> Self {
        let radii = if right {
            [10.5, 15., 15.7, 11.4, 13.4, 10.]
        } else {
            [11., 15.3, 16., 11.6, 14., 10.]
        };
        Self {
            right,
            slices: (0..SHAPE[2])
                .map(|i| Station::new(right, grid(2, i)))
                .collect(),
            lip: std::array::from_fn(|i| {
                pchip(
                    &[188., 191., 194., 201., 209., 213.],
                    &radii,
                    f64::from(grid(0, i)),
                ) as f32
            }),
        }
    }

    pub(super) fn sample(&self, [i, j, k]: [usize; 3]) -> f32 {
        let (x, y, z) = (grid(0, i), grid(1, j), grid(2, k));
        let mut f = self.slices[k].shaft(self.right, x, y, z);
        let ovals = if self.right {
            &profile::RIGHT
        } else {
            &profile::LEFT
        };
        for oval in &ovals[..18] {
            f = oval.blend(f, x, y, z);
        }
        // Articular spool, then the wider inferior lip of the posterior fossa.
        let spool = ((y - 12.).powi(2) + (z - 1112.).powi(2)).sqrt() - self.lip[i];
        f = join(f, spool.max(188. - x).max(x - 213.), 1.8);
        let tilt = if self.right { 0.16 } else { 0.145 };
        let u = (x - 205. - tilt * (z - 1131.)) / (13.1 - 0.22 * (z.clamp(1117., 1145.) - 1131.));
        let v = (y - 28.) / 17.;
        let w = (z - 1131.) / 14.8;
        f = join(f, ((u * u + v * v + w * w).sqrt() - 1.) * 13., -1.25);
        for oval in &ovals[18..] {
            f = oval.blend(f, x, y, z);
        }
        f
    }
}
