//! C2, the PSN 511 anatomical estimate from model/axis.py.
//! Sample the connected zero contour in the original grid order, then
//! simplify and clean up at the study's millimetre scale.

use crate::{Surface, band, decimate, voxel};
use glam::Vec3;

mod field;

#[cfg(test)]
mod tests;

fn contour() -> Surface {
    let mut origin = field::ORIGIN;
    origin[2] += 1563.;
    let field = field::Field::new();
    band::marching_cubes_with(field::SHAPE, origin, field::STEP, |p| field.sample(p))
}

// The only sub-0.048 mm edges in reduced C2 are the three sides of
// one sliver. The study's weld retains its middle vertex in mesh order.
// The following degenerate dissolve and triangulation leave C2 unchanged.
fn weld(mesh: &mut Surface, edges: &mut Vec<[u32; 2]>) {
    let point = |i: u32| Vec3::from(mesh.vertices[i as usize]);
    let mut sliver = mesh
        .triangles
        .iter()
        .copied()
        .find(|&[a, b, c]| {
            [(a, b), (b, c), (c, a)]
                .into_iter()
                .all(|(u, v)| point(u).distance_squared(point(v)) < 0.048_f32.powi(2))
        })
        .expect("C2 reduction leaves a single sliver");
    sliver.sort_unstable();
    let [left, keep, right] = sliver;
    let map = |i: u32| {
        let v = if i == left || i == right { keep } else { i };
        v - u32::from(v > left) - u32::from(v > right)
    };
    mesh.vertices.remove(right as usize);
    mesh.vertices.remove(left as usize);
    mesh.triangles.retain_mut(|face| {
        *face = face.map(map);
        let [a, b, c] = *face;
        a != b && a != c && b != c
    });

    // New links follow the surviving edges. Keep the original order
    // inside both groups for the single-precision neighbour sums.
    let mut links = Vec::new();
    edges.retain_mut(|edge| {
        if edge.contains(&left) || edge.contains(&right) {
            let [a, b] = edge.map(map);
            if a != b {
                links.push([a, b]);
            }
            false
        } else {
            *edge = edge.map(map);
            true
        }
    });
    for [a, b] in links {
        if !edges.contains(&[a, b]) && !edges.contains(&[b, a]) {
            edges.push([a, b]);
        }
    }
}

// bmesh smooth_vert blends towards the mean of adjacent vertices.
fn smooth(vertices: &mut [[f32; 3]], edges: &[[u32; 2]]) {
    let mut sums = vec![(Vec3::ZERO, 0u32); vertices.len()];
    for &[i, j] in edges {
        let (i, j) = (i as usize, j as usize);
        sums[i].0 += Vec3::from(vertices[j]);
        sums[j].0 += Vec3::from(vertices[i]);
        sums[i].1 += 1;
        sums[j].1 += 1;
    }
    for (p, (sum, count)) in vertices.iter_mut().zip(sums) {
        let mean = sum * (1. / count as f32);
        *p = (Vec3::from(*p) * (1. - 0.24) + mean * 0.24).to_array();
    }
}

/// Generate C2 in canonical standing metres, with a polygon ID per triangle.
pub fn generate_with_polygons() -> Vec<(String, Surface, Vec<u32>)> {
    let mesh = contour();
    let edges = voxel::edges(&mesh.triangles);
    let ratio = (38_400. / mesh.triangles.len() as f64) as f32;
    let (mut mesh, mut edges) = decimate::collapse_with_edges(mesh, edges, ratio);
    weld(&mut mesh, &mut edges);
    smooth(&mut mesh.vertices, &edges);
    for p in &mut mesh.vertices {
        let [x, y, z] = *p;
        *p = [x, z, -y].map(|c| (f64::from(c) / 1000.) as f32);
    }
    let ids = (0..mesh.triangles.len() as u32).collect();
    vec![("C2".into(), mesh, ids)]
}
