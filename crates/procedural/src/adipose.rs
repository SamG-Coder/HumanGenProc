//! Subcutaneous envelope from the live skin. The PSN511 registration uses
//! fitted tarsal and muscle surfaces for its lid exclusion. With only skin
//! available we estimate their footprint from the two open eye margins.
//! No stored correspondence, shell coordinates or residuals are required.

use crate::Surface;
use glam::Vec3;
use human_assembly::Mesh;

type Face = [u32; 3];

// A compact list of outgoing edges for each vertex. A directed edge with
// no opposite edge is on an open boundary. Preserve source winding.
fn boundary(count: usize, faces: &[Face]) -> Vec<[u32; 2]> {
    let mut starts = vec![0usize; count + 1];
    for &v in faces.as_flattened() {
        starts[v as usize] += 1;
    }
    for i in 1..starts.len() {
        starts[i] += starts[i - 1];
    }
    let mut targets = vec![0; 3 * faces.len()];
    for &[a, b, c] in faces {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let index = &mut starts[from as usize];
            *index -= 1;
            targets[*index] = to;
        }
    }
    let neighbors = |v: usize| &targets[starts[v]..starts[v + 1]];
    let mut result = Vec::new();
    for a in 0..count {
        for &b in neighbors(a) {
            if !neighbors(b as usize).contains(&(a as u32)) {
                result.push([a as u32, b]);
            }
        }
    }
    result
}

// In the upright, open T09 surface the only openings in the upper head
// are the two eye margins. Infer a tapered coronal ellipse per side, with
// a small medial extension and upper lid following the canthal tilt.
// The 3:2 ellipse is a geometric estimate, scaled to 120% of the measured
// aperture width. The exact muscle footprint is absent from the skin.
fn supports(skin: &Mesh, edges: &[[u32; 2]]) -> Vec<bool> {
    let points = &skin.vertices;
    let (low, high) = points
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), p| {
            (a.min(p[1]), b.max(p[1]))
        });

    let mut excluded = vec![false; points.len()];
    for sign in [-1., 1.] {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        let mut medial = 0.;
        let mut lateral = 0.;
        for &[id, _] in edges {
            let mut p = Vec3::from(points[id as usize]);
            p.x *= sign;
            if p.y <= high - (high - low) * 0.125 || p.x <= 0. {
                continue;
            }
            if p.x < min.x {
                medial = p.y;
            }
            if p.x > max.x {
                lateral = p.y;
            }
            min = min.min(p);
            max = max.max(p);
        }
        let width = max.x - min.x;
        let height = max.y - min.y;
        if width <= height || height <= 0. {
            continue;
        }
        let mid = (min + max) * 0.5;
        let center_y = mid.y + (mid.y - (medial + lateral) * 0.5) * 0.5;
        let slope = (lateral - medial) / width;
        for (&[x, y, z], remove) in points.iter().zip(&mut excluded) {
            if z <= min.z - width * 0.5 || (y - mid.y).abs() > width {
                continue;
            }
            let dx = sign * x - mid.x + height * 0.1;
            let tilt = 0.5 * slope * dx;
            let u = dx / (0.6 * width);
            let v = (y - center_y - tilt) / (0.4 * width + tilt);
            *remove |= u * u + v * v <= 1.;
        }
    }
    // Four simultaneous one-ring expansions, as in registration/repair.py.
    let mut next = excluded.clone();
    for _ in 0..4 {
        for &[a, b, c] in &skin.triangles {
            let [a, b, c] = [a, b, c].map(|v| v as usize);
            if excluded[a] || excluded[b] || excluded[c] {
                next[a] = true;
                next[b] = true;
                next[c] = true;
            }
        }
        excluded.copy_from_slice(&next);
    }
    excluded
}

#[derive(Default, Clone, Copy)]
struct Corner {
    normal: Vec3,
    shortest2: f32,
}

// Cubic approximation of acos used for corner weighting. Preserve f32
// evaluation in millimetres, including normalization before the dot product.
fn angle(cosine: f32) -> f32 {
    let x = cosine.abs();
    let m = if x < 1. { 1. - (1. - x) } else { 1. };
    let poly =
        std::f32::consts::FRAC_PI_2 + m * (-0.213_300_99 + m * (0.077_980_48 - 0.021_640_95 * m));
    let acute = (1. - m).sqrt() * poly;
    if cosine < 0. {
        std::f32::consts::PI - acute
    } else {
        acute
    }
}

fn accumulate<const N: usize, const CLAMP: bool>(
    corners: &mut [Corner],
    points: &[Vec3],
    face: [u32; N],
) {
    let p = face.map(|i| points[i as usize]);
    let mut normal = Vec3::ZERO;
    let mut lengths = [0.; N];
    let mut directions = [Vec3::ZERO; N];
    for i in 0..N {
        let a = p[(i + N - 1) % N];
        let b = p[i];
        normal.x += (a.y - b.y) * (a.z + b.z);
        normal.y += (a.z - b.z) * (a.x + b.x);
        normal.z += (a.x - b.x) * (a.y + b.y);
        let edge = b - a;
        lengths[i] = edge.length_squared();
        directions[i] = edge
            * if lengths[i] > 0. {
                1. / lengths[i].sqrt()
            } else {
                0.
            };
    }
    let normal = normal.normalize_or(Vec3::Z);
    for i in 0..N {
        let next = (i + 1) % N;
        let weight = angle(-directions[i].dot(directions[next]));
        let corner = &mut corners[face[i] as usize];
        corner.normal += normal * weight;
        if CLAMP {
            let shortest = if lengths[i] < lengths[next] {
                lengths[i]
            } else {
                lengths[next]
            };
            corner.shortest2 = if shortest < corner.shortest2 {
                shortest
            } else {
                corner.shortest2
            };
        }
    }
}

// A Blender polygon contributes once per corner. Keep quad diagonals out
// of the edge clamp, notably on the opaque privacy geometry.
fn offset<const CLAMP: bool>(
    points: &[Vec3],
    faces: &[Face],
    quad_starts: &[usize],
    depth: f32,
    clamp_edges: &[[u32; 2]],
) -> Vec<Vec3> {
    let mut corners = vec![
        Corner {
            normal: Vec3::ZERO,
            shortest2: depth * depth
        };
        points.len()
    ];
    let mut quad = quad_starts.iter().copied().peekable();
    let mut i = 0;
    while i < faces.len() {
        if quad.next_if_eq(&i).is_some() {
            let [a, b, c] = faces[i];
            accumulate::<4, CLAMP>(&mut corners, points, [a, b, c, faces[i + 1][2]]);
            i += 2;
        } else {
            accumulate::<3, CLAMP>(&mut corners, points, faces[i]);
            i += 1;
        }
    }
    // Deleting a lid vertex removes its faces but can leave an edge
    // between two retained vertices, even when neither has a face.
    if CLAMP {
        for &[a, b] in clamp_edges {
            let edge2 = points[a as usize].distance_squared(points[b as usize]);
            for i in [a, b] {
                let slot = &mut corners[i as usize].shortest2;
                *slot = slot.min(edge2);
            }
        }
    }
    points
        .iter()
        .zip(corners)
        .map(|(&point, c)| {
            let n = c
                .normal
                .try_normalize()
                .unwrap_or_else(|| point.normalize_or_zero());
            let distance = if CLAMP && c.shortest2 < depth * depth {
                depth * (c.shortest2.sqrt() / depth)
            } else {
                depth
            };
            point - n * distance
        })
        .collect()
}

/// Generate both shells from a matching upright T09 skin in assembly metres.
/// Percent controls thickness. The supplied skin already carries the shape.
/// Vertices follow retained skin order, outer then inner. The lid estimate
/// may change which vertices survive, so use the returned triangles too.
pub fn generate(skin: &Mesh, percent: u8) -> Result<Surface, String> {
    if !(12..=32).contains(&percent)
        || skin.vertices.is_empty()
        || skin.triangles.is_empty()
        || skin.vertices.len() > u32::MAX as usize / 2
        || !skin.vertices.iter().flatten().all(|x| x.is_finite())
        || skin.triangles.iter().any(|&[a, b, c]| {
            a == b || b == c || c == a || a.max(b).max(c) as usize >= skin.vertices.len()
        })
    {
        return Err("Expected a valid T09 surface and a composition of 12 to 32 percent".into());
    }
    let edges = boundary(skin.vertices.len(), &skin.triangles);
    let excluded = supports(skin, &edges);
    let mut index = vec![u32::MAX; skin.vertices.len()];
    let mut points = Vec::with_capacity(skin.vertices.len());
    for (i, &[x, y, z]) in skin.vertices.iter().enumerate() {
        if !excluded[i] {
            index[i] = points.len() as u32;
            points.push(Vec3::new(x, -z, y) * 1000.);
        }
    }
    let mut triangles: Vec<Face> = Vec::with_capacity(skin.triangles.len() * 2);
    let mut quads = Vec::new();
    let mut cut_edges = Vec::new();
    let polygons = &skin.polygon_indices;
    let mut prev = None;
    for (id, &tri) in skin.triangles.iter().enumerate() {
        let t = tri.map(|i| index[i as usize]);
        if t.contains(&u32::MAX) {
            let [a, b, c] = t;
            for [u, v] in [[a, b], [b, c], [c, a]] {
                if u != u32::MAX && v != u32::MAX {
                    cut_edges.push([u, v]);
                }
            }
            continue;
        }
        if let Some(&poly) = polygons.get(id) {
            if prev == Some(poly) {
                let [a, _, c] = triangles[triangles.len() - 1];
                if t[0] == a && t[1] == c {
                    quads.push(triangles.len() - 1);
                }
            }
            prev = Some(poly);
        }
        triangles.push(t);
    }
    if triangles.is_empty() {
        return Err("No skin faces retained".into());
    }
    // Existing boundaries stay open unless their last face is cut.
    // A cut contributes the reverse edge. Opposite pairs cancel, leaving
    // just the exposed edges to bridge without re-indexing the mesh.
    let mut rim: Vec<_> = edges
        .into_iter()
        .map(|e| e.map(|i| index[i as usize]))
        .filter(|e| !e.contains(&u32::MAX))
        .collect();
    rim.extend(cut_edges.iter().map(|&[a, b]| [b, a]));
    let unordered = |&[a, b]: &[u32; 2]| (a.min(b), a.max(b));
    rim.sort_unstable_by_key(unordered);
    drop(index);
    let outer = offset::<false>(&points, &triangles, &quads, 1.4, &[]);
    drop(points);
    let depth = 3. + 0.36 * f32::from(percent - 12);
    let inner = offset::<true>(&outer, &triangles, &quads, depth, &cut_edges);
    let n = outer.len() as u32;
    let vertices = outer
        .into_iter()
        .chain(inner)
        .map(|p| [p.x / 1000., p.z / 1000., -p.y / 1000.])
        .collect();

    triangles.reserve_exact(triangles.len() + rim.len() * 2);
    let mut quad = quads.into_iter().peekable();
    let mut i = 0;
    let count = triangles.len();
    while i < count {
        let [a, b, c] = triangles[i];
        if quad.next_if_eq(&i).is_some() {
            let d = triangles[i + 1][2];
            triangles.push([a + n, d + n, c + n]);
            triangles.push([a + n, c + n, b + n]);
            i += 2;
        } else {
            triangles.push([a + n, c + n, b + n]);
            i += 1;
        }
    }
    // Join corresponding boundary edges with outward-facing quads.
    for group in rim.chunk_by(|a, b| unordered(a) == unordered(b)) {
        let &[[a, b]] = group else {
            continue;
        };
        triangles.push([b, a, a + n]);
        triangles.push([b, a + n, b + n]);
    }
    Ok(Surface {
        vertices,
        triangles,
    })
}

#[cfg(test)]
mod tests;
