//! Estimated PSN511 tibiae from the two distinct study lofts, in their
//! original ring, face and polygon order. Construction uses millimetres.

use crate::{Surface, transverse};

mod left;
mod right;
mod stations;
#[cfg(test)]
mod tests;

const LEFT: &str = "Tibia - left";
const RIGHT: &str = "Tibia - right";

/// Build the two tibiae in standing pose and canonical metre coordinates.
pub fn generate() -> Vec<(String, Surface)> {
    vec![
        (LEFT.to_owned(), left::build()),
        (RIGHT.to_owned(), right::build()),
    ]
}

/// Each pair of shaft or cap triangles shares one source quad. The final
/// triangle fans have one polygon per triangle.
pub fn polygon_ids(name: &str, surface: &Surface) -> Vec<u32> {
    let segments = match name {
        LEFT => left::N,
        RIGHT => right::N,
        _ => panic!("unknown tibia {name}"),
    };
    let quads = (surface.triangles.len() - 2 * segments) / 2;
    (0..quads as u32)
        .flat_map(|id| [id, id])
        .chain(quads as u32..(quads + 2 * segments) as u32)
        .collect()
}

fn g(offset: f64, span: f64) -> f64 {
    (-(offset / span).powi(2)).exp()
}

// Sample the profile linearly in height between adjacent rows.
fn section<const D: usize>(rows: &[[f64; D]], z: f64) -> [f64; D] {
    let hi = rows.partition_point(|p| p[0] < z).clamp(1, rows.len() - 1);
    let (a, b) = (rows[hi - 1], rows[hi]);
    let t = (z - a[0]) / (b[0] - a[0]);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn triangles(
    n: usize,
    rings: usize,
    strips: impl Iterator<Item = usize>,
    left: bool,
) -> Vec<[u32; 3]> {
    let mut faces = Vec::with_capacity(2 * n * rings);
    let bottom = (n * rings) as u32;
    let n = n as u32;
    // Both original meshes use the first diagonal throughout.
    for strip in strips {
        let start = strip as u32 * n;
        for i in 0..n {
            let a = start + i;
            let b = start + (i + 1) % n;
            faces.extend([[a, b, b + n], [a, b + n, a + n]]);
        }
    }
    for i in 0..n {
        let a = if left { i } else { (i + 1) % n };
        faces.push([bottom, a, (a + n - 1) % n]);
    }
    for i in 0..n {
        let start = bottom - n;
        faces.push([bottom + 1, start + i, start + (i + 1) % n]);
    }
    faces
}

fn standing(points: &mut [[f32; 3]], offset: f32, baseline: &[[f64; 3]], widths: &[[f64; 2]; 5]) {
    transverse::baseline(points, baseline);
    for p in &mut *points {
        p[0] += offset;
    }
    transverse::calibrate(points, widths);
    for p in points {
        let [x, y, z] = *p;
        *p = [x, z, -y].map(|v| (f64::from(v) / 1000.) as f32);
    }
}
