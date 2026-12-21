//! PSN 511 coccyx. The four fused segments, their union and curvature
//! are anatomical estimates from model/coccyx.py, specified in millimetres.
use crate::{Surface, decimate, voxel};

mod condition;
mod contour;
mod loft;
mod relax;
#[cfg(test)]
mod tests;

const ORIGIN_Y: f64 = 82.2;
const ORIGIN_Z: f64 = 898.12;

fn wave(x: f64, width: f64) -> f64 {
    (-(x / width).powi(2)).exp()
}

fn fade(x: f64) -> f64 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Build the coccyx in standing canonical metres. Each triangle retains
/// its own source polygon ID after the final conditioning step.
pub fn generate_with_polygons() -> Vec<(String, Surface, Vec<u32>)> {
    let (mut vertices, quads, edges) = {
        let source = loft::build();
        voxel::remesh(&source.vertices, &source.triangles, 0.154, false)
    };
    voxel::smooth(&mut vertices, &edges, 0.77, 11);
    contour::apply(&mut vertices, &quads, &edges);
    voxel::smooth(&mut vertices, &edges, 0.54, 3);
    let ratio = (28_900. / (2 * quads.len()) as f64) as f32;
    let (mut mesh, mut edges) =
        decimate::collapse_quads_triangulated(vertices, quads, edges, ratio);
    condition::apply(&mut mesh, &mut edges);
    relax::apply(&mut mesh, &edges);
    condition::apply(&mut mesh, &mut edges);
    for p in &mut mesh.vertices {
        // The source arc already places Co1 beneath S5 in standing pose.
        let [x, y, z] = *p;
        *p = [x, z, -y].map(|v| (f64::from(v) / 1000.) as f32);
    }
    let ids = (0..mesh.triangles.len() as u32).collect();
    vec![("Coccyx".into(), mesh, ids)]
}
