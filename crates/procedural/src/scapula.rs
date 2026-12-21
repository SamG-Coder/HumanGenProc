//! PSN511 shoulder blades. The left recipe combines five closed lofts in
//! study coordinates (millimetres). The right inherits the resulting
//! polygon layout before the side-specific relief and joint fitting.

use crate::{Surface, decimate, voxel};
use glam::Vec3;

mod loft;
mod relief;

fn g(x: f64, width: f64) -> f64 {
    (-(x / width).powi(2)).exp()
}

fn split(vertices: &[[f32; 3]], indices: [u32; 4]) -> [[u32; 3]; 2] {
    let [a, b, c, d] = indices.map(|i| Vec3::from(vertices[i as usize]));
    let [i, j, k, l] = indices;
    if (b - a).cross(c - a).dot((c - a).cross(d - a)) < 0. {
        [[i, j, l], [j, k, l]]
    } else {
        [[i, j, k], [i, k, l]]
    }
}

fn first_pass() -> Surface {
    let base = loft::construct();
    let (mut vertices, quads, edges) = voxel::remesh(&base.vertices, &base.triangles, 0.52, true);
    voxel::smooth(&mut vertices, &edges, 0.76, 11);
    voxel::smooth(&mut vertices, &edges, 0.79, 12);
    let triangles = quads
        .into_iter()
        .flat_map(|q| split(&vertices, q))
        .collect();
    Surface {
        vertices,
        triangles,
    }
}

fn sculpt() -> (Surface, Vec<u32>) {
    let solid = first_pass();
    let (mut vertices, quads, edges) = voxel::remesh(&solid.vertices, &solid.triangles, 0.46, true);
    drop(solid);
    voxel::smooth(&mut vertices, &edges, 0.68, 6);
    relief::left(&mut vertices, &quads);
    voxel::smooth(&mut vertices, &edges, 0.47, 2);
    decimate::collapse_quads_with_edges(vertices, quads, edges, 0.27, false)
}

fn canonical(mut mesh: Surface) -> Surface {
    for p in &mut mesh.vertices {
        let [x, y, z] = *p;
        *p = [x, z, -y].map(|v| (f64::from(v) / 1000.) as f32);
    }
    mesh
}

/// Generate both scapulae and their original polygon IDs. A surviving
/// quad and two adjacent triangles can have identical tessellations.
/// The edge-collapse pass retains that distinction for both sides.
pub fn generate_with_polygons() -> Vec<(String, Surface, Vec<u32>)> {
    let (left, ids) = sculpt();
    let right = relief::right(&left, &ids);
    vec![
        ("Scapula - left".into(), canonical(left), ids.clone()),
        ("Scapula - right".into(), canonical(right), ids),
    ]
}

/// Generate both scapulae in assembly coordinates, in left then right order.
pub fn generate() -> Vec<(String, Surface)> {
    generate_with_polygons()
        .into_iter()
        .map(|(name, surface, _)| (name, surface))
        .collect()
}

#[cfg(test)]
mod tests;
