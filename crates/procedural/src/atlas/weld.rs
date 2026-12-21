//! Weld short contour edges before relaxation. All points within the
//! merge radius in this recipe are adjacent in the marching cubes mesh.
//! Retain edge orientation and creation order through the weld. They set
//! both the floating-point addition order and the later collapse choices.

use crate::{Surface, voxel};
use glam::Vec3;
use std::collections::HashSet;

const UNSET: u32 = u32::MAX;

fn targets(points: &[[f32; 3]], edges: &[[u32; 2]]) -> Vec<u32> {
    let point = |i: u32| Vec3::from(points[i as usize]);
    let mut short: Vec<_> = edges
        .iter()
        .copied()
        .filter(|&[a, b]| point(a).distance_squared(point(b)) <= 0.0022_f32.powi(2))
        .collect();
    short.sort_unstable();
    let mut target = vec![UNSET; points.len()];
    let mut cluster = Vec::new();
    for group in short.chunk_by(|a, b| a[0] == b[0]) {
        let seed = group[0][0];
        if target[seed as usize] != UNSET {
            continue;
        }
        cluster.clear();
        cluster.extend(
            group
                .iter()
                .map(|e| e[1])
                .filter(|&v| target[v as usize] == UNSET),
        );
        if cluster.is_empty() {
            continue;
        }
        cluster.push(seed);
        // Use the lower index for pairs. For larger clusters the point
        // closest to the centroid wins, with ties broken by index.
        let survivor = if cluster.len() == 2 {
            seed
        } else {
            let centre = cluster.iter().copied().map(point).sum::<Vec3>() / cluster.len() as f32;
            cluster
                .iter()
                .copied()
                .min_by_key(|&v| (point(v).distance_squared(centre).to_bits(), v))
                .unwrap()
        };
        for &v in &cluster {
            target[v as usize] = survivor;
        }
    }
    for (i, v) in target.iter_mut().enumerate() {
        if *v == UNSET {
            *v = i as u32;
        }
    }
    target
}

pub(super) fn clean(surface: &mut Surface) -> Vec<[u32; 2]> {
    let mut edges = voxel::edges(&surface.triangles);
    let targets = targets(&surface.vertices, &edges);
    let mut index = vec![UNSET; targets.len()];
    let mut count = 0;
    for (i, &target) in targets.iter().enumerate() {
        if target as usize == i {
            surface.vertices[count] = surface.vertices[i];
            index[i] = count as u32;
            count += 1;
        }
    }
    surface.vertices.truncate(count);
    let remap = |i: u32| index[targets[i as usize] as usize];
    surface.triangles.retain_mut(|f| {
        let [a, b, c] = f.map(remap);
        // Reversing the face normal keeps its first corner in place.
        *f = [a, c, b];
        a != b && b != c && c != a
    });

    // Surviving edges keep their slots. New edges from changed endpoints
    // follow in the original scan order, excluding duplicates.
    let mut replacements = Vec::new();
    edges.retain_mut(|e| {
        let [a, b] = e.map(|i| index[i as usize]);
        if a != UNSET && b != UNSET {
            *e = [a, b];
            true
        } else {
            let [p, q] = e.map(remap);
            if p != q {
                replacements.push([p, q]);
            }
            false
        }
    });
    let key = |[a, b]: [u32; 2]| [a.min(b), a.max(b)];
    let mut added: HashSet<_> = replacements.iter().copied().map(key).collect();
    for edge in &edges {
        added.remove(edge);
    }
    edges.extend(replacements.into_iter().filter(|&e| added.remove(&key(e))));
    edges
}

// BMesh vertex relaxation uses the average of neighbouring positions,
// distinct from the edge midpoint average of the Smooth modifier.
pub(super) fn relax(vertices: &mut [[f32; 3]], edges: &[[u32; 2]]) {
    let mut sums = vec![Vec3::ZERO; vertices.len()];
    let mut degree = vec![0u32; vertices.len()];
    for &[a, b] in edges {
        degree[a as usize] += 1;
        degree[b as usize] += 1;
    }
    for _ in 0..3 {
        sums.fill(Vec3::ZERO);
        for &[a, b] in edges {
            sums[a as usize] += Vec3::from(vertices[b as usize]);
            sums[b as usize] += Vec3::from(vertices[a as usize]);
        }
        for ((v, &sum), &n) in vertices.iter_mut().zip(&sums).zip(&degree) {
            let mean = sum * (1. / n as f32);
            *v = (Vec3::from(*v) * (1. - 0.57) + mean * 0.57).to_array();
        }
    }
}
