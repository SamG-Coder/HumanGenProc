//! PSN511 LP.py and RP.py in their original millimetre coordinate system.
//! These are two independent photo-constrained reconstructions. The depth
//! fields, insertion sites, relief and standing poses are anatomical estimates.

mod left;
mod outline;
mod right;

use crate::Surface;
use std::f64::consts::TAU;

pub fn generate() -> Vec<(String, Surface)> {
    vec![
        ("Patella - left".into(), left::build()),
        ("Patella - right".into(), right::build()),
    ]
}

fn sq(x: f64) -> f64 {
    x * x
}

fn bounds(points: &[[f64; 3]], axis: usize) -> (f64, f64) {
    points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[axis]), hi.max(p[axis]))
        })
}

fn calibrate(points: &mut [[f64; 3]], axis: usize, span: f64, centre: f64) {
    let (lo, hi) = bounds(points, axis);
    for p in points {
        p[axis] = centre + (p[axis] - (lo + hi) * 0.5) * span / (hi - lo);
    }
}

// adjust.py calibrates the two frontal extents again after Blender has
// converted the sculpt to f32. Its standing pose translates the knee only.
fn pose(
    points: Vec<[f64; 3]>,
    spans: [f64; 2],
    dx: f32,
    dz: f32,
    triangles: Vec<[u32; 3]>,
) -> Surface {
    let mut vertices: Vec<_> = points.into_iter().map(|p| p.map(|a| a as f32)).collect();
    for (axis, span) in [(0, spans[0]), (2, spans[1])] {
        let (lo, hi) = vertices
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p[axis]), hi.max(p[axis]))
            });
        let c = (lo + hi) * 0.5;
        let scale = span / f64::from(hi - lo);
        for v in &mut vertices {
            v[axis] = (f64::from(c) + f64::from(v[axis] - c) * scale) as f32;
        }
    }
    for p in &mut vertices {
        let [x, y, z] = *p;
        *p = [x + dx, z + dz, -y].map(|v| (f64::from(v) / 1000.) as f32);
    }
    Surface {
        vertices,
        triangles,
    }
}

#[derive(Clone, Copy)]
struct Ring {
    start: u32,
    count: u32,
}

impl Ring {
    fn new(start: usize, count: usize) -> Self {
        Self {
            start: start as u32,
            count: count as u32,
        }
    }
    fn at(self, i: u32) -> u32 {
        self.start + i % self.count
    }
}

// At a shared angle LP splits a quad from p to b[j+1]. RP reaches the
// same diagonal by advancing b first. Poles need one triangle per sector.
fn connect(a: Ring, b: Ring, reverse: bool, tris: &mut Vec<[u32; 3]>) {
    let mut emit = |p, q, r| tris.push(if reverse { [p, r, q] } else { [p, q, r] });
    let (mut i, mut j) = (0, 0);
    while i < a.count || j < b.count {
        let p = a.at(i);
        let q = b.at(j);
        let first = (i + 1) * b.count;
        let second = (j + 1) * a.count;
        if first < second {
            i += 1;
            emit(p, q, a.at(i));
        } else if first > second {
            j += 1;
            emit(p, q, b.at(j));
        } else {
            i += 1;
            j += 1;
            if b.count > 1 {
                emit(p, q, b.at(j));
            }
            if a.count > 1 {
                emit(p, b.at(j), a.at(i));
            }
        }
    }
}

#[cfg(test)]
mod tests;
