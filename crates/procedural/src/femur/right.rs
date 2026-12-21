//! Original approved right side from checks/RF/pass1.py with the
//! 0.83 mm spacing set by checks/RF/update.py. The later model/RF.py
//! changes the knee, lesser trochanter, sculpt and sampling density.

use super::{
    g,
    net::{Grid, Net},
};
use crate::field_math::{atan2, cos, sin};
use std::f32::consts::PI;

const GRID: Grid = Grid {
    origin: [9., -48., 448.],
    step: 0.83,
    size: [200, 109, 592],
};

// Windows and WASM powf differ by one or more ulps. Promote
// the single-precision inputs to keep the rounded result stable.
fn power(x: f32, y: f32) -> f32 {
    f64::from(x).powf(f64::from(y)) as f32
}

pub(super) fn separation(z: f32) -> f32 {
    3.2 + 19. * power(((610. - z) / 105.).clamp(0., 1.), 1.6)
        + 9. * power(((z - 772.) / 85.).clamp(0., 1.), 1.25)
}

fn square_or_power(x: f32, p: f64) -> f32 {
    if p == 2. {
        x * x
    } else {
        power(x.abs(), p as f32)
    }
}

struct Form {
    center: [f32; 3],
    radius: [f64; 3],
    tilt: (f64, f64),
    twist: (f64, f64),
    power: f64,
    blend: f64,
}

impl Form {
    fn new(
        center: [f32; 3],
        radius: [f64; 3],
        blend: f64,
        tilt: f64,
        twist: f64,
        power: f64,
    ) -> Self {
        Self {
            center,
            radius,
            blend,
            tilt: tilt.to_radians().sin_cos(),
            twist: twist.to_radians().sin_cos(),
            power,
        }
    }

    fn sample(&self, point: [f32; 3]) -> f64 {
        let [x, y, z] = std::array::from_fn(|i| point[i] - self.center[i]);
        let [rx, ry, rz] = self.radius;
        let p = self.power;
        let scale = rx.min(ry).min(rz);
        // Unrotated axes stay single precision. The angles were double
        // scalars and only promote the participating axes.
        if self.tilt.0 == 0. && self.twist.0 == 0. {
            let length = square_or_power(x / rx as f32, p)
                + square_or_power(y / ry as f32, p)
                + square_or_power(z / rz as f32, p);
            let length = if p == 2. {
                length.sqrt()
            } else {
                power(length, (1. / p) as f32)
            };
            return f64::from((length - 1.) * scale as f32);
        }
        let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
        let (s, c) = self.tilt;
        let (x, z) = (c * x + s * z, c * z - s * x);
        let (s, c) = self.twist;
        let (x, y) = (c * x + s * y, c * y - s * x);
        let term = |v: f64, r: f64, rotated: bool| {
            if !rotated {
                f64::from(square_or_power(v as f32 / r as f32, p))
            } else if p == 2. {
                (v / r).powi(2)
            } else {
                (v / r).abs().powf(p)
            }
        };
        let length =
            term(x, rx, true) + term(y, ry, self.twist.0 != 0.) + term(z, rz, self.tilt.0 != 0.);
        let length = if p == 2. {
            length.sqrt()
        } else {
            length.powf(1. / p)
        };
        (length - 1.) * scale
    }

    fn combine(&self, field: f64, p: [f32; 3]) -> f64 {
        let sign = self.blend.signum();
        let a = field * sign;
        let b = self.sample(p);
        let w = self.blend.abs();
        sign * (a.min(b) - 0.25 / w * (w - (a - b).abs()).max(0.).powi(2))
    }
}

fn hip() -> [Form; 14] {
    let e = Form::new;
    [
        e([121., 6., 883.], [39., 13.2, 16.2], 5., -36., 9., 2.),
        e([143., 9., 879.], [18.5, 19., 23.5], 7., 75., 0., 2.4),
        e([147., 13., 891.], [13., 14., 13.], 5., 28., 0., 2.),
        e([151., -2., 881.], [10.4, 9.6, 14.8], 5., 72., 0., 2.),
        e([143., 9., 856.], [16., 15., 28.], 6., -12., 0., 2.),
        e([121., 21., 849.], [11.5, 9., 8.4], 5., -38., -40., 2.),
        e([129., 20., 854.], [13., 8., 13.], 5., 42., 0., 2.),
        e([137., 24., 868.], [23., 4.8, 5.], 4., 57., 0., 2.),
        e([142., 26., 877.], [6., 4., 6.3], 3., 0., 0., 2.),
        e([138., -6.8, 865.], [22., 3., 4.3], 3., 50., 0., 2.),
        e([138., 11.5, 823.], [30., 4.5, 5.8], 5., 74., 0., 2.),
        e([125., 21., 893.], [7.2, 7.7, 10.], -3., 76., 0., 2.),
        e([88., 0., 907.], [24., 23.7, 22.1], 3., 0., 0., 2.),
        e([65.5, 7.8, 901.], [5., 5.5, 5.5], -1.3, 0., 0., 2.),
    ]
}
fn knee() -> [Form; 15] {
    let e = Form::new;
    [
        e([35., 0., 477.], [15.7, 26., 20.5], 6., 0., -7., 2.3),
        e([78., -2., 477.7], [16.8, 25.5, 21.1], 6., 0., 4., 2.35),
        e([34., 9., 479.], [15., 18.6, 19.8], 6., 0., -9., 2.),
        e([79., 7., 480.], [15.7, 18.7, 20.5], 5., 0., 0., 2.),
        e([57., -16., 492.], [36., 19., 25.], 9., 0., 0., 2.35),
        e([44., -20., 487.], [18.5, 16.7, 22.], 6., -76., 0., 2.),
        e([73., -21., 489.], [17.8, 17.5, 25.], 6., 82., 0., 2.),
        e([23., -1., 489.], [8., 14., 11.], 5., 0., 0., 2.),
        e([26., 7., 499.], [5.5, 7.3, 7.8], 4., 70., 0., 2.),
        e([93., -6., 489.], [6.6, 11., 10.], 6., 0., 0., 2.),
        e([99., 1., 482.], [6.7, 14., 3.8], -3.6, 18., 15., 2.),
        e([56., 12., 467.], [10.1, 31., 20.], -3., 0., 0., 2.17),
        e([56., -2., 455.], [9., 22., 14.], -3., 0., 0., 2.),
        e([56., -42., 490.], [12., 11.7, 30.], -4., -6., 0., 2.),
        e([59., 18., 508.], [20., 8., 15.], -4., 0., 0., 2.),
    ]
}

struct Section {
    z: f32,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    sep: f32,
    ridge: f32,
    plane: f32,
    start: f32,
    end: f32,
}

impl Section {
    fn new(z: f32) -> Self {
        let t = ((z - 490.) / 375.).clamp(0., 1.);
        const H: [f64; 13] = [
            487., 505., 521., 546., 585., 650., 715., 780., 810., 837., 855., 875., 890.,
        ];
        let interp = |r: [f64; 13]| {
            let z = f64::from(z).clamp(H[0], H[12]);
            let j = H.partition_point(|&v| v < z).clamp(1, 12);
            let i = j - 1;
            (r[i] + (r[j] - r[i]) / (H[j] - H[i]) * (z - H[i])) as f32
        };
        Self {
            z,
            cx: 59. + 79. * t,
            cy: -5. + 13. * t - 20. * sin(t * PI),
            rx: interp([
                33., 32., 27., 22., 17., 14.9, 14.6, 15., 16., 17., 19., 19., 16.,
            ]),
            ry: interp([
                24., 24., 21., 17., 15., 14.8, 15.3, 15., 15., 16., 16., 14., 12.,
            ]),
            sep: separation(z),
            ridge: g((z - 707.) / 130.),
            plane: g((z - 704.) / 146.),
            start: ((z - 500.) / 24.).clamp(0., 1.),
            end: ((861. - z) / 19.).clamp(0., 1.),
        }
    }
    fn field(&self, x: f32, y: f32, forms: &[Form]) -> f64 {
        let z = self.z;
        let a = x - self.cx;
        let b = y - self.cy;
        let r = ((a / self.rx).powi(2) + (b / self.ry).powi(2)).sqrt();
        let relief = 2.25 * g((a - self.sep) / 3.3)
            + 1.9 * g((a + self.sep) / 3.1)
            + 1.35 * g(a / 7.8) * self.ridge;
        let mut f = (r - 1.) * 15. - 0.65 * cos(3. * atan2(a, b)) * self.plane;
        f -= relief * (b / 9.).clamp(0., 1.) * self.start * self.end;
        let limit = (486. - z).max(z - 875.);
        f = f.max(limit) + 0.0625 * (4. - (f - limit).abs()).max(0.).powi(2);
        let w = ((z - 495.) / 32.).clamp(0., 1.)
            * ((897. - z) / 25.).clamp(0., 1.)
            * ((x - 107.) / 18. + (802. - z) / 36.).clamp(0., 1.);
        let grain = w
            * (0.08 * sin(0.87 * a + 0.13 * z) * sin(0.7 * b - 0.035 * z)
                + 0.07 * sin(0.62 * a - 0.39 * b + 0.11 * z));
        if forms.is_empty() {
            f64::from(f + grain)
        } else {
            forms
                .iter()
                .fold(f64::from(f), |value, e| e.combine(value, [x, y, z]))
                + f64::from(grain)
        }
    }
}

pub(super) fn net() -> Net {
    let distal = knee();
    let proximal = hip();
    let sections: Vec<_> = GRID.axis(2).into_iter().map(Section::new).collect();
    GRID.build::<true>(|x, y, i| {
        // The 592 heights were split into sixteen slabs. In end slabs
        // the rotated forms promote the combined field to f64.
        let forms: &[Form] = match i / 37 {
            0..=4 => &distal,
            10.. => &proximal,
            _ => &[],
        };
        sections[i].field(x, y, forms)
    })
}
