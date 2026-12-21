//! Mesh operations for the PSN 511 modelling recipes. Coordinates stay in
//! millimetres until the final pose and axis conversion.

use glam::Vec3;
use std::f32::consts::{FRAC_PI_2, PI};

pub(crate) mod cap;
mod extract;
mod field;
mod grid;
mod normals;
mod order;
mod project;
#[cfg(test)]
mod tests;

pub use normals::normals;

/// Enumerate each undirected edge once, retaining the study's traversal
/// order. Expects dense, zero-based indices. The generating workstation
/// grouped large meshes in eight buckets.
/// The order also determines the rounding of the smooth modifier's sums.
pub fn edges<const N: usize>(faces: &[[u32; N]]) -> Vec<[u32; 2]> {
    // Low endpoint indexes a short list of previously seen higher
    // endpoints. Vertex indices here are dense, with only a few neighbours
    // per vertex, so a contiguous list avoids hashing every face corner.
    let size = faces.iter().flatten().max().map_or(0, |&i| i as usize + 1);
    let mut first = vec![u32::MAX; size];
    let mut links: Vec<[u32; 2]> = Vec::with_capacity(faces.len() * N / 2);
    let mut groups: [Vec<_>; 8] = std::array::from_fn(|_| Vec::new());
    let mask = if faces.len() < 1000 { 0 } else { 7 };
    for face in faces {
        let mut prev = face[N - 1];
        for &v in face {
            let pair = [prev.min(v), prev.max(v)];
            let head = &mut first[pair[0] as usize];
            let mut index = *head;
            while index != u32::MAX {
                let [other, next] = links[index as usize];
                if other == pair[1] {
                    break;
                }
                index = next;
            }
            if index == u32::MAX {
                links.push([pair[1], *head]);
                *head = (links.len() - 1) as u32;
                groups[pair[0] as usize & mask].push(pair);
            }
            prev = v;
        }
    }
    let mut result = Vec::with_capacity(links.len());
    for group in groups {
        result.extend(group);
    }
    result
}

/// The SMOOTH modifier moves a vertex toward the mean of incident edge
/// midpoints. Preserve the separate midpoint, averaging and blending steps.
pub fn smooth(vertices: &mut [[f32; 3]], edges: &[[u32; 2]], factor: f32, iterations: usize) {
    let mut sums = vec![Vec3::ZERO; vertices.len()];
    let mut degrees = vec![0u32; vertices.len()];
    for &edge in edges {
        for v in edge {
            degrees[v as usize] += 1;
        }
    }
    for _ in 0..iterations {
        sums.fill(Vec3::ZERO);
        for &[a, b] in edges {
            let (a, b) = (a as usize, b as usize);
            let midpoint = (Vec3::from(vertices[a]) + Vec3::from(vertices[b])) * 0.5;
            sums[a] += midpoint;
            sums[b] += midpoint;
        }
        for ((v, &sum), &n) in vertices.iter_mut().zip(&sums).zip(&degrees) {
            let mean = sum * (1. / n.max(1) as f32);
            *v = ((1. - factor) * Vec3::from(*v) + factor * mean).to_array();
        }
    }
}

// The source computes angle weights with the short square-root polynomial
// approximation of acos. Preserve its rounding even near a right angle.
pub(crate) fn corner_angle(dot: f32) -> f32 {
    let x = 1. - (1. - dot.abs()).max(0.);
    let a = (1. - x).sqrt() * (FRAC_PI_2 + x * (-0.21330099 + x * (0.07798048 - 0.02164095 * x)));
    if dot < 0. { PI - a } else { a }
}

/// Vertex positions in millimetres, quad corners, and the ordered edges used
/// by the following smooth and collapse operations.
pub type QuadMesh = (Vec<[f32; 3]>, Vec<[u32; 4]>, Vec<[u32; 2]>);

/// Reproduce the uniform OpenVDB remesh used by the PSN 511 hyoid,
/// scapula and vertebra recipes. Inputs are closed shells, possibly
/// overlapping. With volume preservation enabled, offset the level set
/// before projecting along the normals back onto the original triangles.
pub fn remesh(
    points: &[[f32; 3]],
    triangles: &[[u32; 3]],
    voxel_size: f32,
    preserve_volume: bool,
) -> QuadMesh {
    assert!(voxel_size > 0. && voxel_size.is_finite());
    if triangles.is_empty() {
        return QuadMesh::default();
    }
    let (mut vertices, mut quads) = {
        let (grid, dist) = field::raw(points, triangles, voxel_size);
        let field = field::normalize(&grid, dist, voxel_size);
        let iso = if preserve_volume {
            0.3 * voxel_size
        } else {
            0.
        };
        extract::extract(&grid, &field, voxel_size, iso)
    };
    let mut edges = edges(&quads);
    if preserve_volume {
        project::project(&mut vertices, &quads, points, triangles, voxel_size * 5.);
    }
    order::organize(&mut vertices, &mut quads, &mut edges);
    (vertices, quads, edges)
}
