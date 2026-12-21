//! Independent left and right ulnae from PSN511/model/LU.py and RU.py.
//! Both fields use the original millimetre grids. The sides differ in
//! section profile, wrist and elbow relief, sampling and smoothing.

use crate::{Surface, band, decimate, field_math, voxel};

mod left;
mod profile;
mod right;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

fn square(x: f32) -> f32 {
    x * x
}

fn g(x: f32) -> f32 {
    field_math::exp(-square(x))
}

fn union(a: f32, b: f32, k: f32) -> f32 {
    a.min(b) - square((k - (a - b).abs()).max(0.)) / (4. * k)
}

fn cut(a: f32, b: f32, k: f32) -> f32 {
    -union(-a, b, k)
}

fn ellipsoid([x, y, z]: [f32; 3], [cx, cy, cz]: [f32; 3], [a, b, c]: [f32; 3]) -> f32 {
    let r2 = square((x - cx) / a) + square((y - cy) / b) + square((z - cz) / c);
    (r2.sqrt() - 1.) * a.min(b).min(c)
}

// Both source surfaces were closed and already outward facing at extraction.
// The face-normal recalculation on opposite sides of the modifier stack
// leaves both meshes unchanged. Neither side has a transverse adjustment.
fn finish(mut mesh: Surface, factor: f32, faces: usize) -> Surface {
    let edges = voxel::edges(&mesh.triangles);
    voxel::smooth(&mut mesh.vertices, &edges, factor, 3);
    let ratio = (faces as f64 / mesh.triangles.len() as f64) as f32;
    let mut result = decimate::collapse_with_edges(mesh, edges, ratio).0;
    for p in &mut result.vertices {
        let [x, y, z] = *p;
        *p = [x, z, -y].map(|v| (f64::from(v) / 1000.) as f32);
    }
    result
}

/// Return the two ulnae in canonical metres, left followed by right.
pub fn generate() -> Vec<(String, Surface)> {
    vec![
        (
            "Ulna - left".to_owned(),
            finish(left::build(), 0.41, 58_500),
        ),
        (
            "Ulna - right".to_owned(),
            finish(right::build(), 0.44, 62_500),
        ),
    ]
}

/// Each triangle was an individual source polygon after decimation.
pub fn polygon_ids(_name: &str, surface: &Surface) -> Vec<u32> {
    (0..surface.triangles.len() as u32).collect()
}
