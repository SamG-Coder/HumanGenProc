//! Subaxial cervical field from PSN511/model/cervical.py. Each column
//! reuses the same projected features for all its Z samples. Array and
//! scalar operations have different precision in the source. Keep f32
//! for the body and ellipsoids, f64 for beam directions and facet planes.
use crate::{
    field_math::{cos, exp, sin},
    sampling::Rng,
};

const MX: [f64; 6] = [15., 15.3, 15.7, 15.95, 16.3, 16.5];
const MY: [f64; 6] = [16., 15.2, 16.2, 19.6, 25.6, 30.575];
const MZ: [f64; 6] = [1553., 1533.75, 1513.25, 1492.5, 1471.5, 1451.4];
const NY: [f64; 6] = [0.64, 0.665, 0.681, 0.704, 0.741, 0.81];
const SEP: [f64; 6] = [0.79, 0.51, 0.54, 0.56, 0.55, 0.52];

fn sat(x: f32) -> f32 {
    x.clamp(0., 1.)
}
fn bell(x: f32) -> f32 {
    exp(-x * x)
}
fn union(a: f64, b: f64, k: f64) -> f64 {
    a.min(b) - (0.25 / k) * (k - (a - b).abs()).max(0.).powi(2)
}
fn intersection(a: f32, b: f32, k: f64) -> f32 {
    a.max(b) + (0.25 / k) as f32 * (k as f32 - (a - b).abs()).max(0.).powi(2)
}

struct Pit {
    x: f32,
    y: f32,
    u: f32,
    v: f32,
    depth: f32,
}

fn pits(i: usize, direction: i32, w: f64, d: f64) -> Vec<Pit> {
    if !matches!((i, direction), (2, -1) | (3, -1) | (3, 1) | (4, 1)) {
        return vec![];
    }
    let mut rng = Rng::seed((i as i32 * 871 + direction) as u64);
    let mut uniform = |a: f64, b: f64| a + (b - a) * rng.random();
    let mut sites = Vec::new();
    for _ in 0..107 {
        let x = uniform(-0.93, 0.93) * w;
        let y = uniform(-0.91, 0.91) * d;
        if (x / w).abs().powf(2.65) + (y / d).abs().powf(2.65) <= 1. {
            sites.push(Pit {
                x: x as f32,
                y: y as f32,
                u: uniform(0.39, 1.09) as f32,
                v: uniform(0.39, 1.17) as f32,
                depth: uniform(0.47, 1.69) as f32,
            });
        }
    }
    sites
}

pub(super) struct Cervical {
    i: usize,
    pub y0: f64,
    pub z0: f64,
    pub step: f64,
    pub tip: f64,
    width: f64,
    depth: f64,
    height: f64,
    plates: [Vec<Pit>; 2],
}

impl Cervical {
    pub fn new(i: usize) -> Self {
        let width = [11.5, 12.1, 12.6, 13.5, 14.1][i];
        let depth = [7.93, 8.14, 8.55, 8.78, 9.32][i];
        Self {
            i,
            width,
            depth,
            height: [6.95, 7.14, 7.15, 7.43, 7.7][i],
            y0: [0., -1., 1., 5., 12.][i],
            z0: [1544., 1523.5, 1503., 1482., 1461.][i],
            step: if i < 2 { 0.325 } else { 0.305 },
            tip: [40.5, 45.5, 48., 55.5, 66.][i],
            plates: [1, -1].map(|s| pits(i, s, width, depth)),
        }
    }

    pub fn column(&self, old_x: f32, y: f32) -> Column {
        let i = self.i;
        let w = self.width;
        let x = old_x
            + (0.55 * sin((y + i as f32 * 4.) * 0.221) + 0.18 * sin(y * 0.72))
                * sat((y - 22.) / 12.);
        let a = x.abs();
        let endplate = Endplate::new(self, old_x, x, y);
        let px = 15. + 0.4 * i as f64;
        let py = 15. + 0.43 * i as f64;
        let l = [24.8, 26.2, 26.7, 28.3, 30.8][i];
        let tip = self.tip;
        let beam = |from, to, radii, bend, k, shear| {
            Part::Beam(Beam::new([a, y], from, to, radii, bend, k, shear))
        };
        let ell = |c, radii, k, tilt| Part::Ellipsoid(Ellipsoid::new([a, y], c, radii, k, tilt));
        let mut parts = Vec::with_capacity(24);
        // Pedicle and articular pillar
        parts.push(beam(
            [w - 2.33, 3., 0.9],
            [px, py, 1.],
            [3.3, 5.1, 3.05, 4.95],
            [0.64, 0.59],
            2.85,
            0.18,
        ));
        parts.push(ell([px, py, 0.2], [5.35, 5.05, 6.33], 2.35, -0.28));
        let facets = [(i, 1.), (i + 1, -1.)].map(|(j, orient)| {
            let n = NY[j];
            let b = (1. - n * n).sqrt();
            let sep = SEP[j];
            let cy = MY[j] - self.y0 - n * sep * orient;
            let cz = MZ[j] - self.z0 - b * sep * orient;
            let f = Facet {
                n,
                b,
                sep,
                orient,
                ax: a - MX[j] as f32,
                ay: y - cy as f32,
                cz,
                dy: y - (MY[j] - self.y0) as f32,
                dz: (MZ[j] - self.z0) as f32,
                width2: (4.42 + 0.07 * i as f64).powi(2),
            };
            parts.push(beam(
                [px, py, 0.],
                [MX[j], cy - 2.95 * n * orient, cz - 2.95 * b * orient],
                [4.5, 5., 4., 3.89],
                [0., 0.],
                2.1,
                0.,
            ));
            parts.push(Part::Facet(f));
            f
        });

        // Bridges at the transverse foramina, then tubercles and the medial wall.
        let ay = [0.25, 0.4, 0.75, 0.22, 2.45][i];
        let t = l - 2.5;
        parts.push(beam(
            [w - 2.6, 0.1, -1.32],
            [t, ay, 0.05],
            [2.34, 2.74, 1.27, 1.93],
            [-0.36, -0.16],
            1.92,
            -0.21,
        ));
        parts.push(beam(
            [px, py - 2., 0.6],
            [l, 9.6, -1.74],
            [3.42, 3.59, 2.35, 3.27],
            [-0.03, -0.51],
            2.48,
            0.23,
        ));
        parts.push(beam(
            [t - 0.5, ay, -2.2],
            [l, 9.5, -2.74],
            [3.15, 1.67, 3.31, 1.8],
            [0.63, -0.77],
            1.78,
            0.,
        ));
        parts.push(ell(
            [t + 0.5, ay, 0.39],
            [
                2.93,
                if i != 4 { 2.51 } else { 1.8 },
                [3.25, 3.81, 4.15, 6.07, 2.14][i],
            ],
            2.12,
            -0.55,
        ));
        parts.push(ell([l + 0.67, 8.93, -0.49], [3.12, 2.51, 3.76], 1.7, 0.34));
        parts.push(ell(
            [w - 0.36, 4.88, 0.05],
            [if i < 4 { 3.83 } else { 4.27 }, 5.6, 4.85],
            2.26,
            0.19,
        ));
        parts.push(ell(
            [l - 3., 4.67, -2.49],
            [if i < 4 { 3.08 } else { 4.7 }, 5.73, 1.66],
            1.61,
            0.05,
        ));
        if i == 4 {
            parts.push(beam(
                [w, 2.7, -1.8],
                [l - 2.6, 3.65, -1.6],
                [1.56, 1.98, 2.12, 1.81],
                [-0.32, -0.5],
                1.68,
                0.,
            ));
        }

        // Lamina, arch and spinous process. C7 has an unpaired tip.
        let j = 26.85 + 0.94 * i as f64;
        parts.push(beam(
            [px, py + 2., 0.9],
            [1.23, j, -0.58],
            [3.01, 6.56, 2.06, 6.42],
            [-1.10, -0.26],
            2.38,
            -0.58,
        ));
        parts.push(ell([0., j + 0.92, -0.3], [6.33, 3.68, 5.47], 2.8, -0.13));
        let end_z = [-2.85, -3.42, -4.89, -6.63, -8.][i];
        let base = tip - if i < 4 { 7.28 } else { 5.6 };
        let radii = if i < 4 {
            [4.19, 5.47, 1.82, 3.44]
        } else {
            [4.19, 5.47, 1.71, 4.2]
        };
        parts.push(beam(
            [0., j + 0.3, -0.68],
            [0., base, end_z * 0.78],
            radii,
            [0.02, 0.32],
            2.54,
            0.,
        ));
        if i < 4 {
            let spread = [4.15, 5.02, 5.35, 4.18][i];
            parts.push(beam(
                [2.88, j, -2.67],
                [1.12, base - 0.4, end_z * 0.78 - 1.54],
                [2.67, 2.66, 1.58, 1.59],
                [-0.34, 0.22],
                2.05,
                0.,
            ));
            parts.push(beam(
                [1.33, base - 2., end_z * 0.72],
                [spread, tip, end_z],
                [2.21, 2.85, 1.65, 2.05],
                [-0.38, 1.31],
                2.12,
                0.4,
            ));
            let side = if x == 0. { 0. } else { x.signum() };
            let tip_y = (tip + 0.18) as f32 + side * 0.49;
            parts.push(ell(
                [spread + 0.27, tip_y as f64, end_z - 0.21],
                [1.58, 2.24, 2.26],
                1.3,
                -0.8,
            ));
            parts.push(ell(
                [0., base + 1., end_z * 0.72 - 0.3],
                [3.17, [4.6, 4.2, 3.8, 5.3][i], 2.34],
                1.9,
                0.2,
            ));
        } else {
            parts.push(beam(
                [3.87, j, -2.8],
                [1., tip - 7., end_z - 2.],
                [1.95, 2.03, 1.17, 1.2],
                [-0.54, 0.39],
                1.4,
                0.,
            ));
            parts.push(ell([0., tip - 2., end_z], [3.1, 5.3, 4.1], 2.43, -0.15));
        }
        parts.push(beam(
            [9.4, j - 5.95, 2.42],
            [1.46, j + 2.5, 2.19],
            [1.67, 1.81, 1.2, 1.8],
            [-0.42, 0.19],
            2.1,
            0.,
        ));
        Column {
            x,
            y,
            i: i as f32,
            endplate,
            parts,
            facets,
        }
    }
}

struct Endplate {
    width: f32,
    depth: f32,
    height: f32,
    a: f32,
    levels: [f32; 2],
    wobble: f32,
    crest: f32,
    lower: f32,
    rough: [f32; 2],
    wall: f32,
    wall_sin: f32,
}

impl Endplate {
    fn new(level: &Cervical, old_x: f32, x: f32, y: f32) -> Self {
        let (width, depth, height) = (level.width as f32, level.depth as f32, level.height as f32);
        let a = x.abs();
        let i = level.i;
        let lips =
            bell((a - (level.width * 0.874) as f32 + 0.10 * y) / 1.49) * bell((y - 1.45) / 5.15);
        let rough = std::array::from_fn(|k| {
            if level.plates[k].is_empty() {
                return 0.;
            }
            let dir = if k == 0 { 1. } else { -1. };
            let u = old_x + 0.28 * sin(y * 1.43 + old_x * 0.83);
            let v = y + 0.23 * sin(old_x * 1.59 + y * 0.42);
            let mut pits = 0.;
            for p in &level.plates[k] {
                pits += p.depth * bell((u - p.x) / p.u) * bell((v - p.y) / p.v);
            }
            let edge = 0.62
                + 0.38 * sin(0.74 * u + 0.89 * v + i as f32)
                + 0.35 * cos(1.13 * u - 0.86 * v + dir);
            let spikes =
                sat(0.45 * sin(2.17 * v + 1.84 * u) + 0.46 * sin(2.61 * u - 0.99 * v + dir) + 0.32);
            let r = radius(a / width, (y + 0.36).abs() / depth);
            let rim = (0.42 * edge + 1.15 * spikes) * bell((r - 0.88) / 0.153) * (1. - 0.8 * lips);
            rim - 1.82 * crate::field_math::tanh(pits / 1.71) * sat((1.02 - r) * 5.)
                + 0.10 * sin(u * 4.9 - 0.7 * v) * cos(3.9 * v)
        });
        Self {
            width,
            depth,
            height,
            a,
            levels: [(level.height - 1.01) as f32, (-level.height + 0.80) as f32],
            wobble: y + 0.12 + 0.43 * sin(x * 0.34 + i as f32) * 0.23,
            // The C7 uncinate lip rises 3.14 mm in the recipe.
            crest: lips * [3.53, 4.13, 4.21, 3.88, 314. / 100.][i],
            lower: 1.13 * bell((y + depth - 0.75) / 2.45),
            rough,
            wall: 0.45 * bell((y + depth - 0.95) / 1.9),
            wall_sin: sin(x * 0.96 + i as f32),
        }
    }

    fn distance(&self, z: f32) -> f32 {
        let q = sat((z.abs() / self.height).powi(2));
        let w = self.width * (0.90 + 0.10 * q);
        let d = self.depth * (0.903 + 0.097 * q);
        let eta = (self.wobble + 0.91 * bell((z + self.height) / 2.8)) / d;
        let r = radius(self.a / w, eta.abs());
        let rr = sat(r).powi(2);
        let upper = self.levels[0]
            + 0.83 * rr
            + 0.62 * bell((r - 0.84) / 0.117)
            + self.crest
            + self.rough[0];
        let lower = self.levels[1] - 0.94 * rr - 0.49 * bell((r - 0.84) / 0.12)
            + 1.45 * ((self.a / self.width) as f64).powi(4) as f32
            - self.lower
            - self.rough[1];
        let wall = (r - 1.) * self.depth + self.wall * bell(z / 2.8) * self.wall_sin;
        intersection(wall, intersection(z - upper, lower - z, 1.1), 1.15)
    }
}

fn radius(u: f32, v: f32) -> f32 {
    // Use a double intermediate so that wasm and native round the
    // powered section radii in the same place.
    let power = |x: f32, p: f32| (x as f64).powf(p as f64) as f32;
    power(power(u, 2.65) + power(v, 2.65), (1.0f64 / 2.65) as f32)
}

struct Beam {
    z0: f32,
    dz: f64,
    bow: f64,
    shear: f64,
    transverse: f64,
    cap: f64,
    vertical: f64,
    scale: f64,
    k: f64,
}

impl Beam {
    fn new(
        [a, y]: [f32; 2],
        from: [f64; 3],
        to: [f64; 3],
        [u, v, du, dv]: [f64; 4],
        [curve, bow]: [f64; 2],
        k: f64,
        shear: f64,
    ) -> Self {
        let [dx, dy, dz] = std::array::from_fn(|i| to[i] - from[i]);
        let dist = dx.hypot(dy);
        let ax = f64::from(a - from[0] as f32);
        let ay = f64::from(y - from[1] as f32);
        let t = (ax * dx + ay * dy) / (dist * dist);
        let q = t.clamp(0., 1.);
        let arc = 4. * q * (1. - q);
        let cross = (ax * dy - ay * dx) / dist - curve * arc;
        let horizontal = u + (du - u) * q;
        let vertical = v + (dv - v) * q;
        Self {
            z0: from[2] as f32,
            dz: dz * q,
            bow: bow * arc,
            shear: cross * shear,
            transverse: (cross / horizontal).powi(2),
            cap: ((t - q) * dist / horizontal).powi(2),
            vertical,
            scale: horizontal.min(vertical),
            k,
        }
    }

    fn distance(&self, z: f32) -> f64 {
        let elevation = f64::from(z - self.z0) - self.dz - self.bow - self.shear;
        ((self.transverse + (elevation / self.vertical).powi(2) + self.cap).sqrt() - 1.)
            * self.scale
    }
}

struct Ellipsoid {
    xy: f32,
    z0: f32,
    tilt: f32,
    height: f32,
    scale: f32,
    k: f64,
}

impl Ellipsoid {
    fn new([a, y]: [f32; 2], center: [f64; 3], radii: [f64; 3], k: f64, tilt: f64) -> Self {
        let [cx, cy, z0] = center.map(|v| v as f32);
        let [u, v, height] = radii.map(|v| v as f32);
        Self {
            xy: ((a - cx) / u).powi(2) + ((y - cy) / v).powi(2),
            z0,
            tilt: tilt as f32 * (y - cy),
            height,
            scale: u.min(v).min(height),
            k,
        }
    }

    fn distance(&self, z: f32) -> f64 {
        (((self.xy + ((z - self.z0 - self.tilt) / self.height).powi(2)).sqrt() - 1.) * self.scale)
            as f64
    }
}

#[derive(Copy, Clone)]
struct Facet {
    n: f64,
    b: f64,
    sep: f64,
    orient: f64,
    ax: f32,
    ay: f32,
    cz: f64,
    dy: f32,
    dz: f32,
    width2: f64,
}

impl Facet {
    fn distance(&self, z: f32) -> f64 {
        let az = f64::from(z) - self.cz;
        let along = f64::from(self.ay) * self.b - az * self.n;
        let normal = self.orient * (f64::from(self.ay * self.n as f32) + az * self.b);
        let rho =
            (f64::from(self.ax) + 0.155 * along).powi(2) / self.width2 + (along / 4.95).powi(2);
        -union(
            (1. - rho.sqrt()) * 4.45,
            union(-normal - 0.31 * rho, 5.1 + normal, 1.1),
            1.32,
        )
    }

    fn clip(&self, f: f64, z: f32) -> f64 {
        let az = z - self.dz;
        let along = f64::from(self.dy) * self.b - f64::from(az * self.n as f32);
        let rad = (f64::from(self.ax * self.ax) + along * along).sqrt();
        let normal = self.orient * (f64::from(self.dy * self.n as f32) + f64::from(az) * self.b);
        let cut = normal + self.sep + 0.28 * (rad / 5.).clamp(0., 1.).powi(2)
            - 1.15 * (rad - 6.9).max(0.).powi(2);
        -union(-f, -cut, 0.34)
    }
}

enum Part {
    Beam(Beam),
    Ellipsoid(Ellipsoid),
    Facet(Facet),
}

pub(super) struct Column {
    i: f32,
    x: f32,
    y: f32,
    endplate: Endplate,
    parts: Vec<Part>,
    facets: [Facet; 2],
}

impl Column {
    pub fn at(&self, z: f32) -> f64 {
        let (x, y) = (self.x, self.y);
        let mut f = f64::from(self.endplate.distance(z));
        for part in &self.parts {
            let (g, k) = match part {
                Part::Beam(b) => (b.distance(z), b.k),
                Part::Ellipsoid(e) => (e.distance(z), e.k),
                Part::Facet(p) => (p.distance(z), 1.55),
            };
            f = union(f, g, k);
        }
        f += f64::from(
            0.081 * sin(x * 0.43 + y * 0.96 + z * 0.71) * cos(y * 0.65 - z * 0.92 + self.i)
                + 0.052 * cos(y * 1.96 + z * 1.13 + x * 0.57) * sin(x * 1.65 + 0.26 * y),
        );
        for facet in self.facets {
            f = facet.clip(f, z);
        }
        f + f64::from(
            0.058
                * sin(1.4 * x + 0.46 * self.i)
                * sin(1.7 * y + 0.29 * x)
                * sin(1.12 * z - 0.54 * y)
                + 0.056 * sin(0.85 * x + 1.21 * y) * cos(0.91 * z - 0.53 * x),
        )
    }
}
