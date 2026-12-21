//! PSN 511 humeri from model/LH.py and model/RH.py. Each field uses its
//! own study sections and articular features. Depth and wear details are
//! anatomical estimates. Work in millimetres until the final registration.

use crate::{Surface, band, decimate, transverse, voxel};

mod field;
mod patch;
mod profile;
mod relief;
mod subdivision;

#[cfg(test)]
mod tests;

const LEFT: &str = "Humerus - left";
const RIGHT: &str = "Humerus - right";

fn simplify(right: bool) -> (Surface, Vec<u32>) {
    let shape = field::Field::new(right);
    let mut mesh = band::marching_cubes_with(field::SHAPE, field::ORIGIN, field::STEP, |p| {
        shape.sample(p)
    });
    let edges = voxel::edges(&mesh.triangles);
    voxel::smooth(&mut mesh.vertices, &edges, 0.55, 4);
    let ratio = (55_000. / mesh.triangles.len() as f64) as f32;
    let (mut mesh, mut edges) = decimate::collapse_with_edges(mesh, edges, ratio);
    patch::wear(&mut mesh, &mut edges, right);
    let mut sub = subdivision::refine(mesh, edges);
    relief::sculpt(&mut sub.vertices, &sub.quads, right);
    let ratio = (118_000. / (2 * sub.quads.len()) as f64) as f32;
    decimate::collapse_quads_with_edges(sub.vertices, sub.quads, sub.edges, ratio, false)
}

// The right field is initially lateral-positive. Mirroring the mesh
// reverses each polygon around its first corner, including folded quads
// tessellated along the secondary diagonal.
fn mirror(mesh: &mut Surface, ids: &[u32]) {
    for p in &mut mesh.vertices {
        p[0] = -p[0];
    }
    let mut i = 0;
    while i < ids.len() {
        if ids.get(i + 1) != Some(&ids[i]) {
            mesh.triangles[i].swap(1, 2);
            i += 1;
        } else {
            let [a, b, c] = mesh.triangles[i];
            let [_, d, e] = mesh.triangles[i + 1];
            let pair = if a == mesh.triangles[i + 1][0] {
                [[a, e, c], [a, c, b]]
            } else {
                [[a, c, b], [c, d, b]]
            };
            mesh.triangles[i..i + 2].copy_from_slice(&pair);
            i += 2;
        }
    }
}

fn build(right: bool) -> (String, Surface, Vec<u32>) {
    let (mut surface, ids) = simplify(right);
    if right {
        mirror(&mut surface, &ids);
    }
    let side = right as usize;
    transverse::baseline(&mut surface.vertices, &profile::BASELINE[side]);
    transverse::calibrate(&mut surface.vertices, &profile::WIDTHS[side]);
    for point in &mut surface.vertices {
        let [x, y, z] = *point;
        *point = [x, z, -y].map(|v| (f64::from(v) / 1000.) as f32);
    }
    let name = if right { RIGHT } else { LEFT };
    (name.to_owned(), surface, ids)
}

/// Generate both humeri in canonical metres with their original polygon IDs.
pub fn generate_with_polygons() -> Vec<(String, Surface, Vec<u32>)> {
    vec![build(false), build(true)]
}

/// Generate the two surfaces in anatomical order, left then right.
pub fn generate() -> Vec<(String, Surface)> {
    generate_with_polygons()
        .into_iter()
        .map(|(name, mesh, _)| (name, mesh))
        .collect()
}

/// Recover polygon grouping by repeating the reduction for one side.
/// Prefer [generate_with_polygons] when generating geometry and IDs together.
pub fn polygon_ids(name: &str, surface: &Surface) -> Vec<u32> {
    let right = match name {
        LEFT => false,
        RIGHT => true,
        _ => panic!("unknown humerus {name}"),
    };
    let ids = simplify(right).1;
    assert_eq!(ids.len(), surface.triangles.len());
    ids
}
