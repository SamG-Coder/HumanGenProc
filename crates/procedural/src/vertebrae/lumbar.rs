//! PSN 511 lumbar field from model/lumbar.py. Each shape is evaluated
//! only in the original clipped subvolume, in model-space millimetres.
use crate::{
    Surface, decimate,
    field_math::{atan2, cos, exp, hypot, pow, sin},
    ossicles::volume::surface_nets_f32,
    sampling::Rng,
    voxel,
};
use glam::Vec3;

const SHAPE: [usize; 3] = [222, 218, 114];
const ORIGIN: [f32; 3] = [-51., -26., -26.];
const STEP: f64 = 0.46;
const Y: [f64; 5] = [16., 12., 11., 15., 25.];
const Z: [f64; 5] = [1142., 1111., 1079., 1046., 1012.];
const HEIGHT: [f64; 5] = [12., 12.3, 12.85, 13., 12.2];
const SLOPE: [f32; 5] = [-0.10, -0.065, -0.01, 0.09, 0.185];
const JOINTS: [[f64; 4]; 6] = [
    [11.6, 48., 1157., 0.],
    [12.6, 44.5, 1126.5, 0.21],
    [13.2, 43.5, 1095., 0.28],
    [14., 46., 1062.5, 0.4],
    [15.3, 55., 1029., 0.55],
    [14.3, 65., 1000., 0.],
];
// Rounded angle bound and phase in the source.
const HALF_TURN: f32 = 314. / 100.;

fn unit(x: f32) -> f32 {
    x.clamp(0., 1.)
}
fn bell(x: f32) -> f32 {
    exp(-x * x)
}
fn union(a: f32, b: f32, k: f32) -> f32 {
    a.min(b) - (k - (a - b).abs()).max(0.).powi(2) / (4. * k)
}
fn blend64(a: f32, b: f64, k: f64) -> f32 {
    let a = f64::from(a);
    (a.min(b) - (k - (a - b).abs()).max(0.).powi(2) / (4. * k)) as f32
}
fn rounded(a: f32, b: f32, r: f32) -> f32 {
    hypot((a + r).max(0.), (b + r).max(0.)) + (a.max(b) + r).min(0.) - r
}
fn uniform(rng: &mut Rng, a: f64, b: f64) -> f64 {
    a + (b - a) * rng.random()
}

struct Grid {
    xyz: [Vec<f32>; 3],
    values: Vec<f32>,
}

impl Grid {
    fn new() -> Self {
        let xyz = std::array::from_fn(|axis| {
            let first = ORIGIN[axis];
            let step = (first + STEP as f32) - first;
            (0..SHAPE[axis]).map(|k| first + k as f32 * step).collect()
        });
        Self {
            xyz,
            values: vec![30.; SHAPE.iter().product()],
        }
    }

    fn apply<F>(&mut self, lo: [f64; 3], hi: [f64; 3], k: f64, column: impl Fn(f32, f32) -> F)
    where
        F: FnMut(f32, f32) -> f32,
    {
        let [x, y, z] = std::array::from_fn(|a| {
            let coords = &self.xyz[a];
            let start = coords.partition_point(|&v| f64::from(v) < lo[a] - k - 2.);
            let end = coords.partition_point(|&v| f64::from(v) < hi[a] + k + 2.);
            start..end
        });
        for i in x {
            for j in y.clone() {
                let mut sample = column(self.xyz[0][i], self.xyz[1][j]);
                let base = (i * SHAPE[1] + j) * SHAPE[2];
                for h in z.clone() {
                    let p = &mut self.values[base + h];
                    *p = sample(self.xyz[2][h], *p);
                }
            }
        }
    }

    fn beam(&mut self, a: [f64; 3], b: [f64; 3], r: [f64; 3], k: f64, tip: f64, cut: bool) {
        let [a, b, r] = [a, b, r].map(|xyz| Vec3::from(xyz.map(|v| v as f32)));
        let line = (b - a) / r;
        let denom = line.dot(line).max(1e-6);
        let pad = r * tip.max(1.) as f32;
        let low = (a.min(b) - pad).as_dvec3().to_array();
        let high = (a.max(b) + pad).as_dvec3().to_array();
        let scale = r.min_element();
        let sign = if cut { -1. } else { 1. };
        self.apply(low, high, k, |x, y| {
            let u = (x - a.x) / r.x;
            let v = (y - a.y) / r.y;
            move |z, prev| {
                let p = Vec3::new(u, v, (z - a.z) / r.z);
                let t = unit(p.dot(line) / denom);
                let f = ((p - t * line).length() - 1. - (tip - 1.) as f32 * t) * scale;
                sign * union(sign * prev, f, k as f32)
            }
        });
    }
}

// Pits and spicules are seeded by level, independently on each endplate.
struct Spot {
    x: f64,
    y: f64,
    amplitude: f64,
    width: Option<f64>,
}
fn plate(rng: &mut Rng, width: f64, depth: f64) -> Vec<Spot> {
    let mut sites = Vec::with_capacity(82);
    for n in 0..82 {
        let angle = uniform(rng, -314. / 100., 314. / 100.);
        let (q, amplitude, width2) = if n < 55 {
            (
                uniform(rng, 0.1, 0.87),
                uniform(rng, 0.32, 1.25),
                Some(uniform(rng, 0.28, 0.91)),
            )
        } else {
            (0.94, -uniform(rng, 0.21, 0.95), None)
        };
        sites.push(Spot {
            x: width * q * angle.cos(),
            y: depth * q * angle.sin(),
            amplitude,
            width: width2,
        });
    }
    sites
}

fn body(grid: &mut Grid, rng: &mut Rng, i: usize, w: f64, d: f64, h: f64) {
    let plates = [plate(rng, w, d), plate(rng, w, d)];
    let idx = i as f32;
    let taper = [0., 0.0007, 0.0013, 0.003, 0.005][i];
    grid.apply([-30., -22., -19.], [30., 22., 19.], 1., |x, y| {
        let alpha = atan2(y, x);
        let back = 4.8 * bell(x / (w * 0.42) as f32) * unit(y / d as f32);
        let r = pow(
            pow((x / (w as f32 + 0.11 * y)).abs(), 2.25) + pow(((y + back) / d as f32).abs(), 2.25),
            (1.0_f64 / 2.25) as f32,
        );
        let ring = (r - 1.) * 17.;
        let lip = (-0.6 + 0.23 * cos(alpha * 19. + idx)) * bell((ring + 1.5) / 1.1);
        let shelf = 1.22 * unit((-ring - 2.3) / 1.5) + 0.45 * (1. - r * r).max(0.);
        let undulation = 0.32 * sin(0.21 * x + idx) * cos(0.34 * y + idx);
        let weight = 2.23 + 0.36 * cos(2. * alpha);
        let effects = plates.each_ref().map(|sites| {
            let mut terms = Vec::new();
            for site in sites {
                let d2 = (f64::from(x) - site.x).powi(2) + (f64::from(y) - site.y).powi(2);
                let exponent = if let Some(w) = site.width {
                    d2 / w
                } else {
                    d2 * 0.9
                };
                // Beyond here even the largest displacement rounds to zero.
                if exponent < 106. {
                    terms.push(site.amplitude * (-exponent).exp());
                }
            }
            terms
        });
        move |z, prev| {
            let zz = (z + y * SLOPE[i]) / (1. - y * taper);
            let wear = 0.34 * sin(4. * alpha + idx)
                + 0.2 * sin(8. * alpha + 0.43 * zz + idx)
                + 0.15 * cos(alpha * 15. + idx - zz * 0.19);
            let waist = weight * bell(0.137 * zz);
            let rim = bell((zz.abs() - h as f32 + 1.) / 1.25);
            let side = ring + waist - 0.85 * rim + wear;
            let end = zz.abs() - h as f32 + lip + shelf + undulation;
            let mut f = rounded(side, end, 0.9);
            let amount = unit((z.abs() - 6.) * 0.3);
            if amount > 0. {
                for &term in &effects[usize::from(z > 0.)] {
                    f = (f64::from(f) + term * f64::from(amount)) as f32;
                }
            }
            union(prev, f, 1.)
        }
    });
}

fn facet(grid: &mut Grid, s: f64, sign: f64, [fx, fy, fz, angle]: [f64; 4]) {
    let (sin, cos) = angle.sin_cos();
    grid.apply(
        [s * fx - 13., fy - 11., fz - 10.],
        [s * fx + 13., fy + 11., fz + 10.],
        1.8,
        |x, y| {
            let d = f64::from(x * s as f32 - fx as f32);
            let v = f64::from(y - fy as f32);
            let b = d * sin + v * cos;
            let n = d * cos - v * sin;
            move |z, prev| {
                let w = z - fz as f32;
                let offset = 0.025 * b * b + f64::from(0.012 * w * w);
                let a = (n + offset) * sign;
                let raw = (((a - 2.9) / 4.95).powi(2)
                    + (b / 6.55).abs().powf(2.55)
                    + f64::from(pow((w / 7.05).abs(), 2.45)))
                .sqrt();
                let r = (raw - 1.) * 5.;
                let t = 0.68 - a;
                let f =
                    (r + 1.05).max(0.).hypot((t + 1.05).max(0.)) + (r.max(t) + 1.05).min(0.) - 1.05;
                blend64(prev, f, 1.8)
            }
        },
    );
}

fn cavity(grid: &mut Grid, sign: f64, [fx, fy, fz, angle]: [f64; 4]) {
    let (sin, cos) = angle.sin_cos();
    grid.apply([-30., 4., fz - 11.], [30., 70., fz + 11.], 1.5, |x, y| {
        let d = f64::from(x.abs() - fx as f32);
        let v = f64::from(y - fy as f32);
        let b = d * sin + v * cos;
        let normal = d * cos - v * sin;
        let r = ((b / 8.).powi(2) + (normal / 8.).powi(2)).sqrt();
        let amount = ((1.34 - r) * 2.).clamp(0., 1.);
        move |z, prev| {
            let w = z - fz as f32;
            let n = normal + 0.025 * b * b + f64::from(0.012 * w * w);
            let t = (n * 3.).clamp(-5.8, 5.8) * amount;
            let f = -(f64::from(w) - t) * sign - 1.25 + f64::from(((23. - y) * 0.64).clamp(0., 9.));
            -blend64(-prev, f, 1.5)
        }
    });
}

fn costal(grid: &mut Grid, i: usize, s: f64, p: f64, span: f64) {
    let a = s * (p - 5.);
    let b = s * (span + 3.);
    let rise = [3.1, 4., 2.65, 1., 2.][i] + 0.55 * s;
    let tilt = [5.2, 6., 7.5, 8., 10.][i];
    let y0 = [22., 21.6, 20.75, 19., 14.][i];
    let idx = i as f64;
    grid.apply([a.min(b), 0., -9.], [a.max(b), 39., 17.], 2.4, |x, y| {
        let x = x * s as f32;
        let t = unit((x - p as f32) / (span - p) as f32);
        let cy = y0 + t * tilt + 2.25 * sin(t * 3.9);
        let cz = 3.7 + rise as f32 * t - 2.55 * sin(t * HALF_TURN) + 1.2 * t * t;
        let flare = bell((t - 0.93) / 0.18);
        let root = (1. - t).powi(2);
        let thick = (2.28 + 0.1 * idx) as f32 + root * (4. + 0.7 * idx) as f32 + flare * 0.88;
        let height = (3.75 + idx * 0.21) as f32 + root * 3.85 + flare * 1.41;
        let v = y - cy;
        move |z, prev| {
            let w = z - cz;
            let a = (v + 0.17 * w) / thick;
            let b = (w - 0.15 * v) / height;
            let side = x - span as f32
                + 0.21 * w
                + 0.055 * w * w
                + 0.19 * v
                + 0.36 * cos(0.65 * w + i as f32);
            let f = rounded(
                ((a * a + b * b).sqrt() - 1.) * 3.,
                side.max((p - 2.8) as f32 - x),
                1.62,
            );
            union(prev, f, 2.4)
        }
    });
}

fn blade(grid: &mut Grid, i: usize, l: f32) {
    grid.apply([-10., 25., -23.], [10., 69., 14.], 3.9, |x, y| {
        let t = unit((y - 33.) / (l - 33.));
        let b = x - 0.56 * sin(2.45 * t + i as f32);
        let fall = 9.1 - 2.68 * sin(HALF_TURN * t).powi(2) + 2.9 * t;
        let width = 2.95 + 2.9 * (1. - t).powi(2) + 2.15 * pow(t, 3.);
        move |z, prev| {
            let a = z + (0.6 + 4.48 * t) - 0.6 * cos(t * 3.);
            let width = width + 1.3 * bell((a.abs() - fall + 1.1) / 1.7);
            let side = rounded(b.abs() - width, a.abs() - fall, 2.2);
            let end = y - l - 0.14 * a + 0.014 * a * a + 0.46 * cos(0.39 * a + i as f32) + 0.21 * b;
            union(prev, rounded(side, (29. - y).max(end), 2.05), 3.9)
        }
    });
}

fn texture(grid: &mut Grid, i: usize) {
    let [xs, ys, zs] = &grid.xyz;
    let idx = i as f32;
    for (u, &x) in xs.iter().enumerate() {
        for (v, &y) in ys.iter().enumerate() {
            let base = (u * ys.len() + v) * zs.len();
            let first = 0.082 * sin(0.82 * x + 0.3 * y + idx);
            for (d, &z) in zs.iter().enumerate() {
                let f = &mut grid.values[base + d];
                // The final cut can only raise the field. Far exterior
                // values cannot be part of a surface crossing.
                if *f > 4. {
                    continue;
                }
                *f += first * cos(0.57 * z - 0.4 * y)
                    + 0.074 * sin(1.6 * x - 0.2 * y + 0.85 * z + idx)
                    + 0.12
                        * cos(0.38 * z + 0.48 * x + 0.33 * y)
                        * sin(1.44 * y + 0.89 * x - 0.55 * z)
                    + 0.075 * sin(1.3 * x - 0.62 * z + idx) * sin(0.53 * y + 0.33 * x + z * 0.23);
            }
        }
    }
}

// Generate the Gaussian sequence even outside the crossing band. The
// previous X sample wraps within a 16-column batch, including the shorter
// final batch, as in the original memory-bounded NumPy implementation.
fn roughen(grid: &mut Grid, i: usize, span: f64, l: f32) {
    let [xs, ys, zs] = &grid.xyz;
    let sy = zs.len();
    let sx = ys.len() * sy;
    let mut rng = Rng::seed(2011 + i as u64);
    let mut noise = vec![0.; 16 * sx];
    for first in (0..xs.len()).step_by(16) {
        let count = 16.min(xs.len() - first);
        for n in &mut noise[..count * sx] {
            *n = rng.normal() as f32;
        }
        for u in 0..count {
            let x = xs[first + u];
            let prior_x = (u + count - 1) % count;
            for (v, &y) in ys.iter().enumerate() {
                let ends = unit((x.abs() - span as f32 + 7.) / 6.) + unit((y - l + 7.) / 6.);
                let prior_y = (v + ys.len() - 1) % ys.len();
                for (d, &z) in zs.iter().enumerate() {
                    let j = u * sx + v * sy + d;
                    let f = &mut grid.values[first * sx + j];
                    if f.abs() > 4. {
                        continue;
                    }
                    let rim = bell(((z + y * SLOPE[i]).abs() - HEIGHT[i] as f32 + 0.8) / 2.8)
                        * unit((20. - y) / 5.);
                    let prior_z = (d + sy - 1) % sy;
                    let adj = noise[u * sx + prior_y * sy + d]
                        + noise[prior_x * sx + v * sy + d]
                        + noise[u * sx + v * sy + prior_z];
                    let n = (noise[j] + 0.5 * adj) * 0.756;
                    *f += (0.028 + 0.078 * rim + 0.052 * ends) * n;
                }
            }
        }
    }
}

fn field(i: usize) -> Vec<f32> {
    let mut grid = Grid::new();
    let mut rng = Rng::seed(5110 + i as u64);
    let w = [20.3, 20.65, 22.3, 23.55, 25.35][i];
    let d = [15.6, 16.4, 16.7, 17.4, 18.][i];
    let h = HEIGHT[i];
    body(&mut grid, &mut rng, i, w, d, h);
    if i < 3 {
        let nx = [1.1, -2.4, 3.1][i];
        let ny = [2.4, -0.4, 2.][i];
        let r = [3.9, 4.4, 3.2][i];
        grid.beam(
            [nx, ny, -h],
            [nx + 0.9, ny + 0.4, -h + 1.35],
            [r, 3., 3.3],
            0.8,
            1.,
            true,
        );
    }
    for s in [-1., 1.] {
        grid.beam(
            [s * 2.6, d, 0.2],
            [s * 3.3, d - 8., 1.2],
            [2.15, 2.3, 1.6],
            1.,
            0.7,
            true,
        );
        for a in [0.55, 0.96, 1.33] {
            let t = a + uniform(&mut rng, -0.11, 0.11);
            let z = uniform(&mut rng, -4.7, 4.7);
            grid.beam(
                [s * (w + 1.) * t.cos(), -(d + 1.) * t.sin(), z],
                [s * (w - 1.2) * t.cos(), -(d - 1.6) * t.sin(), z + 0.6],
                [1.02, 1.16, 0.81],
                0.78,
                0.85,
                true,
            );
        }
    }
    if matches!(i, 1 | 2) {
        let s = if i == 1 { -1. } else { 1. };
        grid.beam(
            [-11., -12., s * 10.6],
            [-13., -16.7, s * 13.3],
            [4.2, 2.2, 1.55],
            1.4,
            0.36,
            false,
        );
    }

    let joints = [(i, 1.), (i + 1, -1.)].map(|(j, sign)| {
        let [x, y, z, angle] = JOINTS[j];
        ([x, y - Y[i], z - Z[i], angle], sign)
    });
    let mut span = 0.;
    let p = [14.8, 15.4, 16.5, 17.7, 19.15][i];
    for s in [-1., 1.] {
        // Pedicles, laminar roots and the inferior notch.
        grid.beam(
            [s * p, 8., 3.2],
            [s * (p - 0.8), 23., 4.1],
            [5. + i as f64 * 0.52, 7.4, 8.05],
            3.4,
            1.03,
            false,
        );
        grid.beam(
            [s * (p - 1.35), 23.5, 2.45],
            [s * 4., 34.5, 0.9],
            [5.35, 5.9, 9.2],
            2.9,
            1.04,
            false,
        );
        grid.beam(
            [s * (p - 1.2), 22., 7.3],
            [s * 4.4, 34.7, 6.6],
            [4.4, 4.45, 4.1],
            2.8,
            0.85,
            false,
        );
        grid.beam(
            [s * (p - 2.2), 25., -2.],
            [s * 5., 35., -4.],
            [4.35, 6.3, 5.7],
            2.2,
            0.98,
            false,
        );
        grid.beam(
            [s * 13., 19., -10.65],
            [s * 25., 18.8, -11.],
            [4., 7., 7.],
            2.45,
            1.,
            true,
        );
        for (joint, dir) in joints {
            let [fx, fy, fz, _] = joint;
            facet(&mut grid, s, dir, joint);
            if dir > 0. {
                grid.beam(
                    [s * (p + 0.3), 25., 5.],
                    [s * (fx + 4.2), fy - 1., fz - 2.],
                    [4., 5., 5.8],
                    2.8,
                    0.83,
                    false,
                );
                grid.beam(
                    [s * (fx + 4.6), fy + 2., fz - 3.],
                    [s * (fx + 4.9), fy + 5.4, fz + 2.7],
                    [2.85, 3.55, 4.],
                    1.45,
                    0.75,
                    false,
                );
            } else {
                grid.beam(
                    [s * (fx - 5.), 32., -3.9],
                    [s * (fx - 4.7), fy + 0.3, fz + 2.],
                    [5., 6., 5.7],
                    2.1,
                    0.78,
                    false,
                );
            }
        }
        span = [35.5, 39.9, 44., 41.2, 38.][i] + uniform(&mut rng, -0.6, 0.6);
        costal(&mut grid, i, s, p, span);
        grid.beam(
            [s * (p + 3.), 24., 2.],
            [s * (p + 7.), 31.2, -1.8],
            [3.1, 3.9, 3.5],
            1.1,
            0.68,
            false,
        );
    }
    let l = [61., 63., 62., 58., 52.][i];
    blade(&mut grid, i, l);
    texture(&mut grid, i);
    for (joint, dir) in joints {
        cavity(&mut grid, dir, joint);
    }
    roughen(&mut grid, i, span, l);
    grid.values
}

fn contour(i: usize) -> Surface {
    let (positions, quads) = surface_nets_f32(SHAPE, &field(i));
    let vertices: Vec<[f32; 3]> = positions
        .into_iter()
        .map(|v| {
            let m = v * STEP;
            [
                (m.x - 51.) as f32,
                (m.y - 26. + Y[i]) as f32,
                (m.z - 26. + Z[i]) as f32,
            ]
        })
        .collect();
    let mut triangles = Vec::with_capacity(quads.len() * 2);
    for q in quads {
        let (a, b) = super::tessellate(&vertices, q);
        triangles.extend([a, b]);
    }
    Surface {
        vertices,
        triangles,
    }
}

// The edit-mode smoothing operator averages complete neighbouring
// vertices in edge order. The smooth modifier averages edge midpoints.
fn smooth(vertices: &mut [[f32; 3]], edges: &[[u32; 2]], factor: f32, selected: Option<&[bool]>) {
    let mut sums = vec![Vec3::ZERO; vertices.len()];
    let mut counts = vec![0usize; vertices.len()];
    for &[a, b] in edges {
        let (a, b) = (a as usize, b as usize);
        sums[a] += Vec3::from(vertices[b]);
        sums[b] += Vec3::from(vertices[a]);
        counts[a] += 1;
        counts[b] += 1;
    }
    for (i, v) in vertices.iter_mut().enumerate() {
        if selected.is_none_or(|m| m[i]) {
            let mean = sums[i] * (1. / counts[i] as f32);
            *v = (Vec3::from(*v) * (1. - factor) + mean * factor).to_array();
        }
    }
}

pub(super) fn build(i: usize) -> (Surface, Vec<u32>) {
    let mesh = contour(i);
    // All five sampled nets contain closed checkerboard tangencies.
    // The recipe resolves those with volume-preserving voxel remeshing.
    let (mut vertices, quads, edges) =
        voxel::remesh(&mesh.vertices, &mesh.triangles, STEP as f32, true);
    smooth(&mut vertices, &edges, 0.35, None);
    smooth(&mut vertices, &edges, 0.42, None);
    let (mut mesh, ids, edges) =
        decimate::collapse_quads_retain_edges(vertices, quads, edges, 0.29);
    // Only L3 has intersections after collapse on the fixed grids.
    if i == 2 {
        relax(&mut mesh, &ids, &edges);
    }
    (mesh, ids)
}

// A projected wall can fold into its neighbour at the inferior notch.
// Detect proper segment crossings on the final triangle loops, then move
// the affected polygons together with a single ring of their neighbours.
fn crossings(mesh: &Surface, ids: &[u32]) -> Vec<bool> {
    use glam::DVec3;
    fn pierces([p, q, r]: [DVec3; 3], [a, b, c]: [DVec3; 3]) -> bool {
        let u = b - a;
        let v = c - a;
        let normal = u.cross(v);
        for (x, y) in [(p, q), (q, r), (r, p)] {
            if [a, b, c].contains(&x) || [a, b, c].contains(&y) {
                continue;
            }
            let left = (x - a).dot(normal);
            let right = (y - a).dot(normal);
            if left * right >= 0. {
                continue;
            }
            let dir = y - x;
            let det = dir.dot(normal);
            let h = (x - a).cross(dir);
            let s = -h.dot(v) / det;
            let t = h.dot(u) / det;
            if s > 0. && t > 0. && s + t < 1. {
                return true;
            }
        }
        false
    }

    struct Bounds {
        index: usize,
        low: Vec3,
        high: Vec3,
    }
    let mut bounds: Vec<_> = mesh
        .triangles
        .iter()
        .enumerate()
        .map(|(index, &face)| {
            let [a, b, c] = face.map(|v| Vec3::from(mesh.vertices[v as usize]));
            Bounds {
                index,
                low: a.min(b).min(c),
                high: a.max(b).max(c),
            }
        })
        .collect();
    bounds.sort_unstable_by(|a, b| a.low.x.total_cmp(&b.low.x));
    let vertices =
        |i: usize| mesh.triangles[i].map(|v| Vec3::from(mesh.vertices[v as usize]).as_dvec3());
    let mut marked = vec![false; ids.last().copied().unwrap() as usize + 1];
    for (j, a) in bounds.iter().enumerate() {
        for b in &bounds[j + 1..] {
            if b.low.x > a.high.x {
                break;
            }
            if b.low.y > a.high.y || a.low.y > b.high.y || b.low.z > a.high.z || a.low.z > b.high.z
            {
                continue;
            }
            let pa = ids[a.index] as usize;
            let pb = ids[b.index] as usize;
            if pa == pb {
                continue;
            }
            let l = vertices(a.index);
            let r = vertices(b.index);
            if pierces(l, r) || pierces(r, l) {
                marked[pa] = true;
                marked[pb] = true;
            }
        }
    }
    marked
}

fn relax(mesh: &mut Surface, ids: &[u32], edges: &[[u32; 2]]) {
    for _ in 0..8 {
        let hit = crossings(mesh, ids);
        if !hit.iter().any(|&v| v) {
            break;
        }
        let mut ring = vec![false; mesh.vertices.len()];
        for (&tri, &id) in mesh.triangles.iter().zip(ids) {
            if hit[id as usize] {
                for v in tri {
                    ring[v as usize] = true;
                }
            }
        }
        let mut mask = ring.clone();
        for &[p, q] in edges {
            mask[p as usize] |= ring[q as usize];
            mask[q as usize] |= ring[p as usize];
        }
        smooth(&mut mesh.vertices, edges, 0.61, Some(&mask));
        super::retessellate(mesh, ids);
    }
}
