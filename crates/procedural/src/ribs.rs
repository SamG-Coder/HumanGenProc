//! PSN 511 estimated rib series, following model/ribs.py. Distances, profile
//! controls and displacements in the construction are in millimetres. The
//! source study uses a shared form for each pair with opposite winding.

use crate::Surface;
use glam::DVec3;

mod arc;
mod profile;
mod section;
#[cfg(test)]
mod tests;

const SEGMENTS: usize = 36;
const HEAD: &[(f64, f64)] = &[(0.24, -3.8), (0.61, -3.4), (0.87, -2.2)];
const COSTAL: &[(f64, f64)] = &[
    (0.95, 0.9),
    (0.81, 1.48),
    (0.59, 0.65),
    (0.36, 0.06),
    (0.17, -0.08),
];
const FLOATING: &[(f64, f64)] = &[(0.85, 0.89), (0.58, 1.32), (0.28, 1.61)];

fn gaussian(x: f64, center: f64, width: f64) -> f64 {
    (-((x - center) / width).powi(2)).exp()
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn build(number: usize) -> Vec<DVec3> {
    let arc = arc::build(number);
    let radii = profile::radii(number, &arc.distances);
    let sweep = section::Sweep {
        number,
        arc: &arc,
        radii: &radii,
    };
    let end = if number <= 10 { COSTAL } else { FLOATING };
    let rows = HEAD.len() + arc.points.len() + end.len();
    let mut points = Vec::with_capacity(rows * SEGMENTS + 2);
    for &(scale, offset) in HEAD {
        sweep.ring(0, scale, offset, &mut points);
    }
    for j in 0..arc.points.len() {
        sweep.ring(j, 1., 0., &mut points);
    }
    for &(scale, offset) in end {
        sweep.ring(arc.points.len() - 1, scale, offset, &mut points);
    }
    for j in [0, (rows - 1) * SEGMENTS] {
        points.push(points[j..j + SEGMENTS].iter().copied().sum::<DVec3>() / SEGMENTS as f64);
    }
    points
}

fn triangulate(points: &[DVec3], left: bool) -> Vec<[u32; 3]> {
    let head = points.len() - 2;
    let last = head - SEGMENTS;
    let mut triangles = Vec::with_capacity(head * 2);
    for row in (0..last).step_by(SEGMENTS) {
        for k in 0..SEGMENTS {
            let p = row + k;
            let q = row + (k + 1) % SEGMENTS;
            let corners = if left {
                [p, q, q + SEGMENTS, p + SEGMENTS]
            } else {
                [p, p + SEGMENTS, q + SEGMENTS, q]
            };
            let [a, b, c, d] = corners.map(|id| id as u32);
            let [p, q, r, s] = corners.map(|id| points[id]);
            // Keep the primary diagonal unless its two normals oppose one another.
            if (q - p).cross(r - p).dot((r - p).cross(s - p)) < 0. {
                triangles.extend([[a, b, d], [b, c, d]]);
            } else {
                triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
    }
    for (row, mid, reverse) in [(0, head, left), (last, head + 1, !left)] {
        for k in 0..SEGMENTS {
            let p = (row + k) as u32;
            let q = (row + (k + 1) % SEGMENTS) as u32;
            triangles.push(if reverse {
                [p, mid as u32, q]
            } else {
                [p, q, mid as u32]
            });
        }
    }
    triangles
}

/// One source quad for each two shaft triangles. The two terminal fans
/// consist of individual triangles, each with its own polygon ID.
pub fn polygon_ids(_name: &str, surface: &Surface) -> Vec<u32> {
    let quads = (surface.triangles.len() - 2 * SEGMENTS) / 2;
    (0..quads as u32)
        .flat_map(|id| [id, id])
        .chain(quads as u32..(quads + 2 * SEGMENTS) as u32)
        .collect()
}

/// Generate the 12 pairs in anatomical order, left then right, in canonical metres.
pub fn generate() -> Vec<(String, Surface)> {
    let mut meshes = Vec::with_capacity(24);
    for number in 1..=12 {
        let points = build(number);
        for (side, left) in [("left", true), ("right", false)] {
            // Match the study mesh's single-precision coordinates before axis conversion.
            let vertices = points
                .iter()
                .map(|p| {
                    let x = if left { p.x } else { -p.x };
                    [x, p.z, -p.y].map(|v| (f64::from(v as f32) / 1000.) as f32)
                })
                .collect();
            let triangles = triangulate(&points, left);
            meshes.push((
                format!("Rib {number} - {side}"),
                Surface {
                    vertices,
                    triangles,
                },
            ));
        }
    }
    meshes
}
