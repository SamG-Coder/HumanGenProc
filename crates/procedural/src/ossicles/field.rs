//! Implicit fields used for the three ossicles, in millimetres. Sweeps take
//! the minimum distance to a moving sphere with linearly varying radius.

use super::volume::surface_nets;
use glam::DVec3;

pub(crate) type Point = [f64; 3];

pub(crate) struct Part {
    shape: Shape,
    blend: f64,
    cut: bool,
}

enum Shape {
    Ellipsoid {
        center: DVec3,
        radii: DVec3,
    },
    Sweep {
        start: DVec3,
        axis: DVec3,
        length: f64,
        radius: f64,
        slope: f64,
        bias: f64,
    },
}

pub(crate) fn ellipsoid(center: Point, radii: Point, blend: f64) -> Part {
    Part {
        shape: Shape::Ellipsoid {
            center: center.into(),
            radii: radii.into(),
        },
        blend,
        cut: false,
    }
}

pub(super) fn cut(center: Point, radii: Point, blend: f64) -> Part {
    Part {
        cut: true,
        ..ellipsoid(center, radii, blend)
    }
}

pub(super) fn sweep(start: Point, end: Point, radius: f64, tip: f64, blend: f64) -> Part {
    let start = DVec3::from(start);
    let span = DVec3::from(end) - start;
    let length = span.length();
    let slope = (tip - radius) / length;
    Part {
        shape: Shape::Sweep {
            start,
            axis: span / length,
            length,
            radius,
            slope,
            bias: slope / (1. - slope * slope).sqrt(),
        },
        blend,
        cut: false,
    }
}

impl Shape {
    fn bounds(&self) -> (DVec3, DVec3) {
        match *self {
            Self::Ellipsoid { center, radii } => (center - radii, center + radii),
            Self::Sweep {
                start,
                axis,
                length,
                radius,
                slope,
                ..
            } => {
                let end = start + axis * length;
                let tip = radius + slope * length;
                (
                    (start - radius).min(end - tip),
                    (start + radius).max(end + tip),
                )
            }
        }
    }

    fn distance(&self, p: DVec3) -> f64 {
        match *self {
            Self::Ellipsoid { center, radii } => {
                let q = (p - center) / radii;
                let d = q.length();
                if d > 0. {
                    (d - 1.) * (d / (q / radii).length())
                } else {
                    -radii.min_element()
                }
            }
            Self::Sweep {
                start,
                axis,
                length,
                radius,
                slope,
                bias,
            } => {
                let v = p - start;
                let along = v.dot(axis);
                let t = (along + bias * (v - along * axis).length()).clamp(0., length);
                (v - t * axis).length() - (radius + slope * t)
            }
        }
    }

    /// Bound values throughout a cube. A sweep is a minimum of unit-Lipschitz
    /// fields. The ellipsoid gradient correction lies between its extreme radii.
    fn range(&self, p: DVec3, half: f64) -> [f64; 2] {
        match *self {
            Self::Ellipsoid { center, radii } => {
                let q = (p - center).abs();
                let a = ((q - half).max(DVec3::ZERO) / radii).length() - 1.;
                let b = ((q + half) / radii).length() - 1.;
                let (min, max) = (radii.min_element(), radii.max_element());
                [(a * min).min(a * max), (b * min).max(b * max)]
            }
            Self::Sweep { .. } => {
                let d = self.distance(p);
                let reach = 3f64.sqrt() * half;
                [d - reach, d + reach]
            }
        }
    }
}

fn smooth_min(a: f64, b: f64, blend: f64) -> f64 {
    let w = (blend - (a - b).abs()).max(0.);
    a.min(b) - (0.25 / blend) * (w * w)
}

fn field(parts: &[&Part], point: DVec3) -> f64 {
    let mut d = parts[0].shape.distance(point);
    if parts[0].cut {
        d = -d;
    }
    for part in &parts[1..] {
        let a = if part.cut { -d } else { d };
        let b = part.shape.distance(point);
        let near = smooth_min(a, b, part.blend);
        d = if part.cut { -near } else { near };
    }
    d
}

/// Smooth min is monotone in both arguments. Outside its blend radius, the
/// smaller argument wins outright. Retain the contributing terms in order.
fn contributors<'a>(
    parts: &'a [Part],
    center: DVec3,
    half: f64,
    active: &mut Vec<&'a Part>,
) -> [f64; 2] {
    active.clear();
    let mut range = [f64::INFINITY; 2];
    for part in parts {
        let [lo, hi] = if part.cut {
            [-range[1], -range[0]]
        } else {
            range
        };
        let [a, b] = part.shape.range(center, half);
        if hi + part.blend < a {
            continue;
        }
        if b + part.blend < lo {
            active.clear();
        }
        active.push(part);
        let min = smooth_min(lo, a, part.blend);
        let max = smooth_min(hi, b, part.blend);
        range = if part.cut { [-max, -min] } else { [min, max] };
    }
    range
}

fn sample(parts: &[Part], step: f64, origin: DVec3, [nx, ny, nz]: [usize; 3]) -> Vec<f64> {
    // The extra grid step around each tile includes both endpoints of every
    // possible crossing. Uniform tiles only need their sign retained.
    const TILE: usize = 6;
    let offset = (TILE - 1) as f64 * 0.5;
    let half = (offset + 1.) * step;
    let mut active = Vec::with_capacity(parts.len());
    let mut grid = vec![1.; nx * ny * nz];
    for i in (0..nx).step_by(TILE) {
        for j in (0..ny).step_by(TILE) {
            for k in (0..nz).step_by(TILE) {
                let center = origin + (DVec3::new(i as f64, j as f64, k as f64) + offset) * step;
                let [lo, hi] = contributors(parts, center, half, &mut active);
                if lo > 0. {
                    continue;
                }
                for x in i..(i + TILE).min(nx) {
                    for y in j..(j + TILE).min(ny) {
                        let base = (x * ny + y) * nz;
                        let end = (k + TILE).min(nz);
                        if hi < 0. {
                            grid[base + k..base + end].fill(-1.);
                        } else {
                            for z in k..end {
                                let p = DVec3::new(x as f64, y as f64, z as f64);
                                grid[base + z] = field(&active, origin + step * p);
                            }
                        }
                    }
                }
            }
        }
    }
    grid
}

/// Construct the padded sampling grid around the ordered smooth unions.
pub(crate) fn mesh(parts: &[Part], step: f64) -> (Vec<[f32; 3]>, Vec<[u32; 4]>) {
    let (mut low, mut high) = parts[0].shape.bounds();
    for part in &parts[1..] {
        if !part.cut {
            let (a, b) = part.shape.bounds();
            low = low.min(a) - part.blend * 0.25;
            high = high.max(b) + part.blend * 0.25;
        }
    }
    let size = ((high - low) / step).ceil() + 6.;
    let origin = (low + high - (size - 1.) * step) * 0.5;
    let dims = size.to_array().map(|n| n as usize);
    let grid = sample(parts, step, origin, dims);
    let (v, quads) = surface_nets(dims, &grid);
    let vertices = v
        .into_iter()
        .map(|p| (origin + p * step).as_vec3().to_array())
        .collect();
    (vertices, quads)
}
