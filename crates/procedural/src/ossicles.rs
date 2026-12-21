//! PSN 511 middle ear. Each pair begins with the same estimated anatomy in
//! millimetres as model/ears.py. The volume, refinements, smoothing and quadric
//! collapse all precede registration and reflection.

use crate::{Surface, decimate, voxel};
use model::Bone;

pub(crate) mod field;
mod model;
#[cfg(test)]
mod tests;
pub(crate) mod volume;

fn build(bone: Bone) -> (Surface, Vec<u32>) {
    let (step, parts) = bone.controls();
    let (mut vertices, quads) = field::mesh(&parts, step);
    for point in &mut vertices {
        bone.refine(point);
    }
    let edges = voxel::edges(&quads);
    voxel::smooth(&mut vertices, &edges, 0.48, 8);
    let ratio = (17_500. / quads.len() as f64).min(1.) as f32;
    let (mut surface, ids) =
        decimate::collapse_quads_with_edges(vertices, quads, edges, ratio, false);
    for v in &mut surface.vertices {
        // The study stores each translated component in a float before
        // converting to the canonical right-handed coordinate system.
        let x = (f64::from(v[0]) - 0.23) as f32;
        let z = v[2] + 1589.;
        *v = [x, z, -v[1]].map(|value| (f64::from(value) / 1000.) as f32);
    }
    (surface, ids)
}

fn reflect(left: &Surface, ids: &[u32]) -> Surface {
    let mut right = left.clone();
    for v in &mut right.vertices {
        v[0] = -v[0];
    }
    // Reversal keeps the first polygon corner fixed. For a rejoined quad
    // this reverses both triangles and exchanges their order.
    for (id, tri) in right.triangles.iter_mut().enumerate() {
        let other = if id > 0 && ids[id - 1] == ids[id] {
            id - 1
        } else if ids.get(id + 1) == Some(&ids[id]) {
            id + 1
        } else {
            id
        };
        let [a, b, c] = left.triangles[other];
        *tri = [a, c, b];
    }
    right
}

/// Generate all six ossicles in canonical metres. Each mesh includes the
/// source polygon ID per triangle, so a caller need not rerun simplification
/// to distinguish a rejoined quad from two adjacent triangular polygons.
///
/// These positions precede the exporter's neutral armature evaluation.
/// Its single-precision operations shift vertices by up to 0.358 µm in the
/// reference assembly. At ossicle scale this changes packed normals despite
/// exact face order. Reproducing that evaluation requires the full precision
/// of the shared axial landmarks before rounding to the exported CSV.
pub fn generate_with_polygons() -> Vec<(String, Surface, Vec<u32>)> {
    let mut meshes = Vec::with_capacity(6);
    for bone in [Bone::Incus, Bone::Malleus, Bone::Stapes] {
        let (left, ids) = build(bone);
        let right = reflect(&left, &ids);
        meshes.push((format!("{bone:?} - left"), left, ids.clone()));
        meshes.push((format!("{bone:?} - right"), right, ids));
    }
    meshes
}
