//! PSN511/model/LF.py. Distances in mm. The source computes the
//! centreline and oriented ellipsoids at f64, several local offsets
//! at f32, and rounds the combined field to f32 before extraction.

use super::{
    g, gaussian,
    net::{Grid, Net},
};
use crate::field_math::sin;
use glam::DVec3;

const GRID: Grid = Grid {
    origin: [7., -51., 447.],
    step: 0.68,
    size: [246, 139, 723],
};

fn union(a: f64, b: f64, width: f64) -> f64 {
    a.min(b) - 0.25 / width * (width - (a - b).abs()).max(0.).powi(2)
}
fn cut(a: f64, b: f64, width: f64) -> f64 {
    -union(-a, b, width)
}

struct Ellipsoid {
    center: [f32; 3],
    radii: DVec3,
    frame: [DVec3; 3],
    power: f64,
}

impl Ellipsoid {
    fn new(center: [f32; 3], r: [f64; 3], axis: [f64; 3], power: f64) -> Self {
        let n = DVec3::from(axis).normalize();
        let u = DVec3::Y.cross(n).normalize();
        Self {
            center,
            radii: r.into(),
            frame: [u, n.cross(u), n],
            power,
        }
    }
    fn sample(&self, p: [f32; 3]) -> f64 {
        let delta = DVec3::from(std::array::from_fn(|i| f64::from(p[i] - self.center[i])));
        let uvw = DVec3::from(self.frame.map(|e| delta.dot(e))) / self.radii;
        let extent = if self.power == 2. {
            uvw.length()
        } else {
            uvw.abs()
                .powf(self.power)
                .element_sum()
                .powf(1. / self.power)
        };
        (extent - 1.) * self.radii.min_element()
    }
}

// Height-dependent cubic Hermite profile with the original nonuniform
// finite differences (one-sided at each end).
fn curve(z: f64, v: [f64; 14]) -> f64 {
    const H: [f64; 14] = [
        469., 482., 497., 511., 532., 562., 615., 680., 742., 798., 832., 854., 875., 892.,
    ];
    let k = H.partition_point(|&a| a < z).clamp(1, H.len() - 1) - 1;
    let slope = |i: usize| {
        let lo = i.saturating_sub(1);
        let hi = (i + 1).min(H.len() - 1);
        (v[hi] - v[lo]) / (H[hi] - H[lo])
    };
    let derivative = |i: usize| {
        if i == 0 || i == H.len() - 1 {
            slope(i)
        } else {
            let a = H[i] - H[i - 1];
            let b = H[i + 1] - H[i];
            -b / (a * (a + b)) * v[i - 1] + (b - a) / (a * b) * v[i] + a / (b * (a + b)) * v[i + 1]
        }
    };
    let dx = H[k + 1] - H[k];
    let t = ((z - H[k]) / dx).clamp(0., 1.);
    (1. - t).powi(2) * ((1. + 2. * t) * v[k] + t * derivative(k) * dx)
        + t * t * ((3. - 2. * t) * v[k + 1] + (t - 1.) * derivative(k + 1) * dx)
}

struct Section {
    z: f32,
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    twist: f64,
    diaph: f64,
    medial: f64,
    lateral: f64,
    lips: f64,
    gluteal: f64,
    pectineal: f64,
    popliteal: f64,
}

impl Section {
    fn new(z: f32) -> Self {
        let distal = g((z - 500.) / 70.);
        let f = |v| curve(f64::from(z), v);
        Self {
            z,
            cx: f([
                57., 57., 57., 58., 63., 70., 82., 98., 111., 123., 130., 135., 138., 142.,
            ]),
            cy: f([
                -9., -10., -10., -11., -12., -14., -18., -20., -19., -15., -11., -6., 0., 5.,
            ]),
            rx: f([
                31., 35., 35., 30., 22.8, 18., 15.1, 14.53, 14.65, 15.65, 17.22, 18.25, 18.9, 14.,
            ]),
            ry: f([
                18., 22., 23., 21., 18.5, 16.7, 15.6, 14.9, 15.4, 15.8, 16., 16.5, 17., 13.,
            ]),
            twist: f64::from(0.075 * crate::field_math::tanh((z - 721.) / 98.)),
            diaph: f64::from(g((z - 678.) / 171.)),
            medial: f64::from(-0.166 - 1.23 * distal - 0.99 * g((z - 865.) / 47.)),
            lateral: f64::from(0.22 + 1.01 * distal + 0.67 * g((z - 872.) / 67.)),
            lips: f64::from(1.92 + 0.13 * sin(z * 0.24)) * f64::from(g((z - 677.) / 202.)),
            gluteal: f64::from(g((z - 816.) / 46.)),
            pectineal: f64::from(g((z - 821.) / 25.)),
            popliteal: f64::from(g((z - 513.) / 42.)),
        }
    }

    fn shaft(&self, x: f32, y: f32) -> f64 {
        let u = (f64::from(x) - self.cx) / self.rx;
        let v = (f64::from(y) - self.cy) / self.ry;
        let q = u.atan2(v) + self.twist;
        let mut core = ((u * u + v * v).sqrt() - 1.) * self.rx;
        core -=
            (1.27 * (3. * q).cos() + 0.24 * (2. * q).sin() - 0.19 * (4. * q).sin()) * self.diaph;
        core -= (gaussian((q - self.lateral) / 0.185) + 0.91 * gaussian((q - self.medial) / 0.17))
            * self.lips;
        core -= 1.08 * gaussian((q - 0.64) / 0.29) * self.gluteal;
        core -= 1.02 * gaussian((q + 0.37) / 0.105) * self.pectineal;
        core += 3.7 * gaussian(q / 0.68) * self.popliteal;
        cut(
            cut(core, f64::from(self.z - 479.), 13.),
            f64::from(882. - self.z),
            9.,
        )
    }
}

fn condyles() -> [Ellipsoid; 19] {
    let e = Ellipsoid::new;
    let z = [0., 0., 1.];
    [
        e(
            [37.5, 1.6, 479.6],
            [16.2, 30.5, 23.6],
            [0.04, 0.21, 1.],
            2.25,
        ),
        e(
            [39., -10., 474.2],
            [16.6, 21.4, 17.9],
            [0.01, 0.07, 1.],
            2.45,
        ),
        e(
            [40.7, -20.4, 482.],
            [16.7, 15.55, 21.8],
            [-0.09, 0.15, 1.],
            2.18,
        ),
        e([23.2, -1., 489.], [7.7, 14., 13.2], [0.30, -0.21, 1.], 2.),
        e([25.7, 5.5, 499.4], [6.7, 11., 16.2], [0.50, 0.18, 1.], 2.),
        e([15.5, 7., 478.4], [3.1, 11.8, 5.5], [0.03, -0.64, 1.], 2.),
        e([28., 11., 496.7], [6., 9., 9.], [0.22, 0.07, 1.], 2.),
        e(
            [76.9, 0.4, 480.3],
            [17.4, 29., 23.8],
            [-0.04, 0.21, 1.],
            2.25,
        ),
        e(
            [75., -10., 474.2],
            [16.6, 21.4, 17.9],
            [-0.01, 0.07, 1.],
            2.45,
        ),
        e(
            [73.3, -20.4, 484.6],
            [16.7, 17.6, 23.9],
            [0.09, 0.15, 1.],
            2.18,
        ),
        e([90.8, -1., 488.5], [7.7, 14., 13.2], [-0.3, -0.21, 1.], 2.),
        e([88.3, 5.5, 499.4], [6.7, 11., 16.2], [-0.50, 0.18, 1.], 2.),
        e([98.5, 7., 478.4], [5.4, 11.8, 5.5], [0.03, -0.64, 1.], 2.),
        e([86., 11., 496.7], [6., 9., 9.], [0.22, 0.07, 1.], 2.),
        e([25.5, 5., 505.], [4.5, 6., 7.8], [0.47, -0.05, 1.], 2.),
        e([57., -19.5, 482.], [23., 13., 17.], z, 2.),
        e([56., 17., 461.], [10.2, 37., 29.], [0.03, -0.18, 1.], 2.65),
        e([57., 24., 485.], [17., 14., 13.], [0.02, 0.55, 1.], 2.4),
        e([55.8, -47., 479.], [17.8, 17.9, 39.], [0.12, 0.015, 1.], 2.),
    ]
}

fn hip() -> [Ellipsoid; 13] {
    let e = Ellipsoid::new;
    let z = [0., 0., 1.];
    [
        e(
            [119.5, 6.2, 883.6],
            [16.5, 12.8, 41.1],
            [-32., -6.3, 23.4],
            2.,
        ),
        e(
            [144., 5., 883.5],
            [18.5, 17.9, 24.1],
            [0.19, 0.19, 1.],
            2.45,
        ),
        e(
            [144., 11.5, 902.],
            [10.8, 11.4, 11.4],
            [-0.62, 0.12, 1.],
            2.,
        ),
        e([151., -4., 892.], [10.8, 10.5, 13.], [0.19, 0.13, 1.], 2.),
        e([132., 16.5, 902.], [8.7, 9.5, 17.], [-0.43, -0.07, 1.], 2.),
        e([165., 7.8, 891.], [6.6, 10.6, 12.8], [-0.13, -0.12, 1.], 2.),
        e([135., -20., 885.], [12.5, 8., 12.6], z, 2.),
        e([119.3, 8.7, 853.3], [8.6, 9.4, 13.2], [-0.76, 0.58, 1.], 2.),
        e([115., 13., 858.], [5.6, 5.9, 7.], [-0.6, 0.54, 1.], 2.),
        e([133., 17., 877.], [5.6, 5.6, 33.], [0.82, 0.12, 1.], 2.),
        e([139., 21., 884.], [5., 4.1, 7.], [0.77, 0., 1.], 2.),
        e([88., 0., 907.], [23.55, 23.68, 23.6], z, 2.),
        e([64.4, 6.7, 902.1], [4.55, 5.45, 4.6], z, 2.),
    ]
}

fn knee_field(forms: &[Ellipsoid; 19], mut f: f64, p: [f32; 3]) -> f64 {
    let ell = |i: usize| forms[i].sample(p);
    for side in [0, 7] {
        let arc = union(union(ell(side), ell(side + 1), 7.), ell(side + 2), 9.);
        f = union(f, arc, 7.);
        f = union(f, ell(side + 3), 6.);
        f = union(f, ell(side + 4), 7.);
        f = cut(f, ell(side + 5), 3.);
        f = union(f, ell(side + 6), 5.);
    }
    f = union(f, ell(14), 4.);
    f = union(f, ell(15), 7.);
    f = cut(f, ell(16), 5.);
    f = cut(f, ell(17), 5.);
    f = cut(f, ell(18), 6.);
    let [x, y, z] = p;
    let lip = 2.8 * g((x - 56.) / 7.);
    f -= f64::from(0.77 * g((z - 499. - 0.19 * (x - 56.) + lip) / 2.2) * g((y + 33.) / 9.));
    f += f64::from(0.84 * g((z - 502. - 0.19 * (x - 56.) + lip) / 3.1) * g((y + 30.) / 9.));
    f -= f64::from(0.96 * g((x - 70.) / 6.4) * g((y + 37.) / 4.) * g((z - 486.) / 13.));
    f + f64::from(0.91 * g((z - 495. - 0.25 * (x - 57.)) / 2.6) * g((y - 23.) / 7.8))
}

fn hip_field(forms: &[Ellipsoid; 13], mut f: f64, p: [f32; 3]) -> f64 {
    let ell = |i: usize| forms[i].sample(p);
    for (i, width) in [9., 9., 7., 7., -5., -4., -4., 6., 4., 6., 4.]
        .into_iter()
        .enumerate()
    {
        f = if width > 0. {
            union(f, ell(i), width)
        } else {
            cut(f, ell(i), -width)
        };
    }
    let [x, y, z] = p;
    let line = x - (132. + 0.775 * (z - 873.));
    f -= f64::from(
        (3.74 * g(line / 5.01) + 1.65 * g(line / 10.)) * g((z - 875.) / 28.) * g((y + 10.) / 11.),
    );
    f += f64::from(1.57 * g((line + 9.) / 6.7) * g((z - 872.) / 20.) * g((y + 9.) / 11.));
    let trail = x - (132. + 0.78 * (z - 877.));
    f -= f64::from(
        (3.5 * g(trail / 5.) + g(trail / 10.)) * g((z - 876.) / 23.) * g((y - 21.) / 11.),
    );
    f += f64::from(1.98 * g((trail + 8.) / 6.) * g((z - 881.) / 23.) * g((y - 19.) / 12.));
    f -= f64::from(1.05 * g((trail - 3.) / 6.) * g((z - 888.) / 7.) * g((y - 21.) / 7.));
    let head = cut(ell(11), ell(12), 1.6);
    let proj = 0.797 * (x - 88.) + 0.16 * y - 0.584 * (z - 907.);
    union(f, head, 4.6) - f64::from(0.37 * g((proj - 12. - 0.055 * y) / 2.)) * gaussian(head / 2.8)
}

pub(super) fn net() -> Net {
    let knee = condyles();
    let hip = hip();
    let sections: Vec<_> = GRID.axis(2).into_iter().map(Section::new).collect();
    GRID.build::<false>(|x, y, i| {
        let sec = &sections[i];
        let p = [x, y, sec.z];
        let f = sec.shaft(x, y);
        // The original evaluator processes 18 consecutive heights together.
        let f = if i < 9 * 18 {
            knee_field(&knee, f, p)
        } else if i >= 27 * 18 {
            hip_field(&hip, f, p)
        } else {
            f
        };
        f64::from(f as f32)
    })
}
