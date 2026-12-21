//! PSN 511 estimated vertebral anatomy, from model/cervical.py,
//! model/thoracic.py, model/lumbar.py and model/sacrum.py.
//! The profiles, joint planes, cortical relief and sampling grid use
//! millimetres. Convert to standing canonical metres after edge collapse.

use crate::{Surface, decimate, voxel};
use glam::Vec3;

mod cervical;
mod lumbar;
mod nets;
mod sacrum;
#[cfg(test)]
mod tests;
mod thoracic;

// Blender computes loop triangles on the final displaced polygons.
// Re-evaluate each surviving quad after cortical relief and smoothing.
fn retessellate(mesh: &mut Surface, polygons: &[u32]) {
    for (i, ids) in polygons.windows(2).enumerate() {
        if ids[0] != ids[1] {
            continue;
        }
        let [a, b, c] = mesh.triangles[i];
        let [u, v, d] = mesh.triangles[i + 1];
        let quad = if a == u { [a, b, c, d] } else { [a, b, v, d] };
        let (first, second) = tessellate(&mesh.vertices, quad);
        mesh.triangles[i] = first;
        mesh.triangles[i + 1] = second;
    }
}

fn tessellate(vertices: &[[f32; 3]], [a, b, c, d]: [u32; 4]) -> ([u32; 3], [u32; 3]) {
    let [p, q, r, s] = [a, b, c, d].map(|i| Vec3::from(vertices[i as usize]));
    if (q - p).cross(r - p).dot((r - p).cross(s - p)) < 0. {
        ([a, b, d], [b, c, d])
    } else {
        ([a, b, c], [a, c, d])
    }
}

fn subaxial(i: usize) -> Surface {
    let (vertices, quads) = nets::build(i);
    let mut edges = voxel::edges(&quads);
    // The C3–C7 recipe applies triangulation before calculating the
    // decimation quadrics. The normals must already be triangle normals.
    let triangles = decimate::triangulate(&vertices, &quads, &mut edges);
    let target = if i < 2 { 44_000. } else { 56_500. };
    let ratio = (target / triangles.len() as f64) as f32;
    let (mesh, _) = decimate::collapse_with_edges(
        Surface {
            vertices,
            triangles,
        },
        edges,
        ratio,
    );
    mesh
}

fn metres(mut mesh: Surface) -> Surface {
    for p in &mut mesh.vertices {
        let [x, y, z] = *p;
        *p = [x / 1000., z / 1000., -y / 1000.];
    }
    mesh
}

/// C3–C7, T1–T12, L1–L5 and Sacrum in anatomical order. Each mesh
/// includes one polygon ID per triangle. Adjacent triangles with a
/// shared ID correspond to a single retained quad in the source.
pub fn generate_with_polygons() -> Vec<(String, Surface, Vec<u32>)> {
    let mut out = Vec::with_capacity(23);
    for i in 0..5 {
        let mesh = metres(subaxial(i));
        let ids = (0..mesh.triangles.len() as u32).collect();
        out.push((format!("C{}", i + 3), mesh, ids));
    }
    for i in 0..12 {
        let (mesh, ids) = thoracic::build(i);
        out.push((format!("T{}", i + 1), metres(mesh), ids));
    }
    for i in 0..5 {
        let (mesh, ids) = lumbar::build(i);
        out.push((format!("L{}", i + 1), metres(mesh), ids));
    }
    let sacrum = metres(sacrum::build());
    let ids = (0..sacrum.triangles.len() as u32).collect();
    out.push(("Sacrum".into(), sacrum, ids));
    out
}

/// Generate the spinal series in standing canonical metres.
pub fn generate() -> Vec<(String, Surface)> {
    generate_with_polygons()
        .into_iter()
        .map(|(name, mesh, _)| (name, mesh))
        .collect()
}
