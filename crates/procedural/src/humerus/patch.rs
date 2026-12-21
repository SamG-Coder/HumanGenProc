//! One local edge split around each shoulder's recorded wear patch. The
//! posterior lip and shallow depressions are estimates from the study.

use crate::{Surface, decimate};
use glam::Vec3;
use std::collections::HashMap;

fn rim([x, y, z]: [f32; 3]) -> (f64, f64) {
    (
        f64::from(x) - 175.,
        0.66 * (f64::from(y) - 19.) + 0.75 * (f64::from(z) - 1397.),
    )
}

fn selected(a: Vec3, b: Vec3, right: bool) -> bool {
    if right {
        [a, b]
            .iter()
            .all(|p| (p.x - 190.).abs() < 8. && p.y.abs() < 9. && p.z > 1419.)
            && a.distance(b) > 0.39
    } else {
        let p = (a + b) * 0.5;
        let (u, t) = rim(p.to_array());
        p.y > 9.
            && p.z > 1387.
            && p.z < 1409.
            && (u / 10.).powi(2) + ((t + 1.) / 10.).powi(2) < 1.
            && a.distance(b) > 0.36
    }
}

fn split(mesh: &mut Surface, edges: &mut Vec<[u32; 2]>, right: bool) {
    let mut mid = HashMap::new();
    let old_edges = edges.len();
    for i in 0..old_edges {
        let [a, b] = edges[i];
        let p = Vec3::from(mesh.vertices[a as usize]);
        let q = Vec3::from(mesh.vertices[b as usize]);
        if selected(p, q, right) {
            let id = mesh.vertices.len() as u32;
            mesh.vertices.push((p + (q - p) * 0.5).to_array());
            mid.insert((a.min(b), a.max(b)), id);
            edges[i] = [id, b];
            edges.push([a, id]);
        }
    }
    let lookup = |u: u32, v: u32| mid.get(&(u.min(v), u.max(v))).copied();
    let mut boundary = Vec::new();
    // Original faces are visited backwards for grid filling. The partial
    // splits leave boundary quads to triangulate in ascending face order.
    for i in (0..mesh.triangles.len()).rev() {
        let [a, b, c] = mesh.triangles[i];
        match (lookup(a, b), lookup(b, c), lookup(c, a)) {
            (Some(x), Some(y), Some(z)) => {
                mesh.triangles[i] = [a, x, z];
                mesh.triangles.extend([[z, y, c], [z, x, y], [x, b, y]]);
                edges.extend([[z, y], [z, x], [y, x]]);
            }
            (Some(x), None, Some(z)) => {
                boundary.push((i, [x, b, c, z]));
                mesh.triangles.push([a, x, z]);
                edges.push([x, z]);
            }
            (Some(x), Some(y), None) => {
                mesh.triangles[i] = [x, b, y];
                boundary.push((mesh.triangles.len(), [a, x, y, c]));
                mesh.triangles.push([0; 3]);
                edges.push([x, y]);
            }
            (None, Some(y), Some(z)) => {
                mesh.triangles[i] = [z, y, c];
                boundary.push((mesh.triangles.len(), [a, b, y, z]));
                mesh.triangles.push([0; 3]);
                edges.push([y, z]);
            }
            (Some(x), None, None) => boundary.push((i, [a, x, b, c])),
            (None, Some(y), None) => boundary.push((i, [a, b, y, c])),
            (None, None, Some(z)) => boundary.push((i, [a, b, c, z])),
            (None, None, None) => {}
        }
    }
    boundary.sort_unstable_by_key(|&(i, _)| i);
    let quads: Vec<_> = boundary.iter().map(|&(_, q)| q).collect();
    let splits = decimate::triangulate(&mesh.vertices, &quads, edges);
    for ((idx, _), &triangle) in boundary.iter().zip(&splits) {
        mesh.triangles[*idx] = triangle;
    }
    mesh.triangles.extend_from_slice(&splits[quads.len()..]);
}

fn posterior_patch(points: &mut [[f32; 3]]) {
    let pits = [
        (-3.5, -2.0, 0.92, 0.46),
        (-1.5, -3.5, 0.75, 0.41),
        (0.25, -1.65, 0.94, 0.55),
        (2.5, -2.65, 0.88, 0.5),
        (3.9, -1.2, 0.65, 0.28),
        (0.55, -4.65, 0.68, 0.34),
    ];
    for p in points {
        if p[1] < 9. || p[2] <= 1387. || p[2] >= 1409. {
            continue;
        }
        let (u, t) = rim(*p);
        if u.abs() > 11. || t.abs() > 10. {
            continue;
        }
        let mut offset =
            0.11 * (-(u / 6.2).powi(4) - ((t - 1.35 + 0.045 * u * u) / 0.95).powi(2)).exp();
        for (a, b, r, depth) in pits {
            offset -= depth * (-((u - a).powi(2) + (t - b).powi(2)) / (r * r)).exp();
        }
        p[1] += 0.75 * offset as f32;
        p[2] -= 0.66 * offset as f32;
    }
}

// A vertical ray over the tubercle. Search only triangles that can
// contribute to superior hits in the sampled span.
fn superior_patch(mesh: &Surface) -> [[f64; 5]; 7] {
    let candidates: Vec<_> = mesh
        .triangles
        .iter()
        .filter_map(|t| {
            let tri = t.map(|i| Vec3::from(mesh.vertices[i as usize]).as_dvec3());
            if tri.iter().all(|p| p.z < 1419.)
                || tri.iter().all(|p| p.x < 184.)
                || tri.iter().all(|p| p.x > 195.)
                || tri.iter().all(|p| p.y < -5.)
                || tri.iter().all(|p| p.y > 6.)
            {
                None
            } else {
                Some(tri)
            }
        })
        .collect();
    let top = |x: f64, y: f64| {
        let x = f64::from(x as f32);
        let y = f64::from(y as f32);
        let mut z = f64::NEG_INFINITY;
        for &[a, b, c] in &candidates {
            let u = b - a;
            let v = c - a;
            let d = u.x * v.y - v.x * u.y;
            let s = ((x - a.x) * v.y - (y - a.y) * v.x) / d;
            let t = ((y - a.y) * u.x - (x - a.x) * u.y) / d;
            if s >= 0. && t >= 0. && s + t <= 1. {
                z = z.max(a.z + s * u.z + t * v.z);
            }
        }
        f64::from(z as f32)
    };
    [
        (-4.9, -0.7, 0.85, 0.42),
        (-3.1, 0.9, 0.66, 0.36),
        (-1.4, -1.1, 0.77, 0.46),
        (0.45, 0.55, 0.94, 0.50),
        (2.4, -0.9, 0.75, 0.44),
        (3.9, 1.1, 0.64, 0.37),
        (5.6, -0.25, 0.9, 0.52),
    ]
    .map(|(y, dx, width, depth)| {
        let x = (0..28)
            .map(|j| 186. + f64::from(j) * 0.25)
            .min_by(|&a, &b| top(a, y).total_cmp(&top(b, y)))
            .unwrap()
            + dx;
        [x, y, top(x, y), width, depth]
    })
}

pub(super) fn wear(mesh: &mut Surface, edges: &mut Vec<[u32; 2]>, right: bool) {
    if right {
        let pits = superior_patch(mesh);
        split(mesh, edges, true);
        for p in &mut mesh.vertices {
            let [x, y, z] = p.map(f64::from);
            if z <= 1419. || (x - 190.).abs() >= 10. {
                continue;
            }
            let mut dip = 0.;
            for [i, j, h, w, d] in pits {
                dip += d * (-((x - i).powi(2) + (y - j).powi(2) + (z - h).powi(2)) / (w * w)).exp();
            }
            p[2] = (z - dip) as f32;
        }
    } else {
        split(mesh, edges, false);
        posterior_patch(&mut mesh.vertices);
    }
}
