//! Reconstruct the two T11 marginal returns from the T09 lid openings,
//! T07 sclera/cornea and T04 rectus muscles. The construction follows
//! PSN511-registration/lining.py at rest, including the estimated relief
//! at the medial canthus. No T11 samples or attachment indices are inputs.

use crate::Surface;
use glam::Vec3;
use human_assembly::Mesh;
use std::collections::BTreeMap;

mod projection;
#[cfg(test)]
mod tests;

const EDGES: usize = 42;
const SAMPLES: usize = 6;
const RING: usize = EDGES * SAMPLES;
const DEPTH: usize = 12;

// Blender's node graph evaluates in single precision millimetres.
// Keep canonical X, Y (up), Z (anterior) axes throughout.
fn mm(point: [f32; 3]) -> Vec3 {
    Vec3::from_array(point) * 1000.
}

fn lid(skin: &Mesh, sign: f32) -> Result<Vec<Vec3>, String> {
    // Recover only open edges of the upper face on this side. Neither the
    // order of the skin vertices nor its triangulation diagonals are needed.
    // Interior neighbors occur twice around a vertex, so their IDs cancel
    // under XOR. At a boundary the two remaining neighbors have distinct
    // IDs. This lets us sort just the candidate boundary edges.
    let mut odd = vec![0; skin.vertices.len()];
    for &[a, b, c] in &skin.triangles {
        for (i, j, k) in [(a, b, c), (b, c, a), (c, a, b)] {
            *odd.get_mut(i as usize).ok_or("Invalid skin index")? ^= j ^ k;
        }
    }
    let candidate = |i: u32| {
        let p = skin.vertices[i as usize];
        odd[i as usize] != 0 && p[1] > 1.5 && sign * p[0] > 0.
    };
    let mut edges = Vec::new();
    for &[a, b, c] in &skin.triangles {
        for (i, j) in [(a, b), (b, c), (c, a)] {
            if candidate(i) && candidate(j) {
                edges.push((i.min(j), i.max(j)));
            }
        }
    }
    edges.sort_unstable();
    let mut links = BTreeMap::<u32, Vec<u32>>::new();
    for group in edges.chunk_by(|a, b| a == b) {
        if let &[(i, j)] = group {
            links.entry(i).or_default().push(j);
            links.entry(j).or_default().push(i);
        }
    }
    if links.len() != EDGES || links.values().any(|v| v.len() != 2) {
        return Err("Expected a closed 42-edge lid margin".into());
    }
    let position = |i: u32| mm(skin.vertices[i as usize]);
    let first = *links
        .keys()
        .min_by(|&&a, &&b| position(a).x.abs().total_cmp(&position(b).x.abs()))
        .ok_or("Missing lid margin")?;
    // Start at the nasal corner and proceed along the upper lid.
    let mut points = Vec::with_capacity(EDGES);
    let mut current = first;
    while let Some(neighbors) = links.remove(&current) {
        points.push(position(current));
        let [a, b] = [neighbors[0], neighbors[1]];
        current = if points.len() == 1 {
            if position(a).y > position(b).y { a } else { b }
        } else if links.contains_key(&a) {
            a
        } else {
            b
        };
    }
    if points.len() != EDGES || !points.iter().all(|v| v.is_finite()) {
        return Err("Disconnected or invalid lid margin".into());
    }
    Ok(points)
}

fn subdivide(points: &[Vec3]) -> Vec<Vec3> {
    (0..RING)
        .map(|i| {
            let a = i / SAMPLES;
            let b = (a + 1) % EDGES;
            let t = (i % SAMPLES) as f32 / SAMPLES as f32;
            points[a] * (1. - t) + points[b] * t
        })
        .collect()
}

// The reference selects points 2 mm anterior to each original lid vertex.
fn anterior(skin: &Mesh, edge: &[Vec3]) -> Vec<Vec3> {
    // Each target is no more than 2 mm from its own original vertex.
    // Points outside the expanded target bounds cannot win a search.
    let offset = Vec3::Z * 2.;
    let pad = Vec3::splat(2.);
    let min = edge.iter().copied().fold(Vec3::INFINITY, Vec3::min) + offset - pad;
    let max = edge.iter().copied().fold(Vec3::NEG_INFINITY, Vec3::max) + offset + pad;
    let head: Vec<_> = skin
        .vertices
        .iter()
        .filter(|v| v[1] > 1.56)
        .copied()
        .map(mm)
        .filter(|p| p.cmpge(min).all() && p.cmple(max).all())
        .collect();
    let outer: Vec<_> = edge
        .iter()
        .map(|&p| {
            let target = p + offset;
            head.iter()
                .copied()
                .min_by(|a, b| {
                    a.distance_squared(target)
                        .total_cmp(&b.distance_squared(target))
                })
                .unwrap_or(p)
        })
        .collect();
    subdivide(&outer)
}

// The estimated medial relief occupies a 3 by 5 mm ellipse.
const HALF_WIDTH: f32 = 1.5;
const HALF_HEIGHT: f32 = 2.5;

fn relief_center(rim: &[Vec3], sign: f32) -> Result<Vec3, String> {
    let x = rim[0].x + sign * HALF_WIDTH;
    let mut crossings = Vec::new();
    for (i, a) in rim.iter().enumerate() {
        let b = rim[(i + 1) % RING];
        if a.x.min(b.x) <= x && x < a.x.max(b.x) {
            crossings.push(a.y + (x - a.x) * (b.y - a.y) / (b.x - a.x));
        }
    }
    if let [top, bottom] = crossings[..] {
        Ok(Vec3::new(x, (top + bottom) * 0.5, 0.))
    } else {
        Err("Missing medial aperture for the lining relief".into())
    }
}

fn triangles(left: bool) -> Vec<[u32; 3]> {
    let mut faces = Vec::with_capacity(2 * DEPTH * RING);
    for i in 0..DEPTH * RING {
        let j = i / RING * RING + (i + 1) % RING;
        let [a, b, c, d] = if left {
            [i + RING, j + RING, j, i]
        } else {
            [i, j, j + RING, i + RING]
        }
        .map(|i| i as u32);
        faces.extend([[a, b, c], [a, c, d]]);
    }
    faces
}

/// Generate one rest-pose marginal conjunctiva in canonical metres. Only the named
/// ocular surfaces for this side are read from `meshes`.
pub fn generate(skin: &Mesh, left: bool, meshes: &[Mesh]) -> Result<Surface, String> {
    let sign = if left { 1. } else { -1. };
    let edge = lid(skin, sign)?;
    let rim = subdivide(&edge);
    let center = relief_center(&rim, sign)?;
    let front = anterior(skin, &edge);
    let targets = projection::targets(&rim, left, meshes)?;
    let mut vertices = Vec::with_capacity(targets.len());
    for (i, target) in targets.into_iter().enumerate() {
        let column = i % RING;
        let t = (i / RING) as f32 / DEPTH as f32;
        let p = rim[column] * (1. - t) + target * t;
        let d = p - center;
        let r2 = (d.x / HALF_WIDTH).powi(2) + (d.y / HALF_HEIGHT).powi(2);
        let relief = (1. - r2).max(0.).powi(2) * 4. * t * (1. - t) * HALF_WIDTH;
        let axis = (front[column] - rim[column]).normalize_or_zero();
        vertices.push(((p + axis * relief) / 1000.).to_array());
    }
    Ok(Surface {
        vertices,
        triangles: triangles(left),
    })
}
