//! One level of Catmull-Clark subdivision on the capped ring grid.
//! Preserve coarse point, edge point, then face point order so that
//! original polygon indices remain usable for shading and attachments.

use glam::{DVec3, Vec3};
use std::collections::HashMap;

pub(super) type Quad = [usize; 4];

// A triangle repeats its first vertex in the last slot.
fn cage(count: usize, n: usize) -> Vec<Quad> {
    let base = count - 2;
    let mut faces = Vec::with_capacity(base + n);
    for p in 0..base - n {
        let v = if (p + 1) % n == 0 { p + 1 - n } else { p + 1 };
        faces.push([p, v, v + n, p + n]);
    }
    for (centre, start) in [(base, 0), (base + 1, base - n)] {
        for j in 0..n {
            faces.push([centre, start + j, start + (j + 1) % n, centre]);
        }
    }
    faces
}

fn edge(a: usize, b: usize) -> [usize; 2] {
    [a.min(b), a.max(b)]
}

// The source mesh builder grouped deduplicated edges into eight sets,
// using the low three bits of the smaller endpoint. Each set retains the
// order of first use, starting at each face's closing edge.
fn edge_ids(faces: &[Quad], count: usize) -> HashMap<[usize; 2], usize> {
    let mut ids = HashMap::with_capacity(count + faces.len() - 2);
    let mut counts = [0; 8];
    for &[a, b, c, d] in faces {
        for (p, q) in [(d, a), (a, b), (b, c), (c, d)] {
            if p == q {
                continue;
            }
            let key = edge(p, q);
            ids.entry(key).or_insert_with(|| {
                let len = &mut counts[key[0] & 7];
                *len += 1;
                *len - 1
            });
        }
    }
    let mut offset = count;
    let offsets = counts.map(|k| {
        let start = offset;
        offset += k;
        start
    });
    for (key, id) in &mut ids {
        *id += offsets[key[0] & 7]
    }
    ids
}

#[derive(Default, Clone)]
struct Fan {
    adjacent: DVec3,
    opposite: DVec3,
    count: f64,
}

pub(super) fn refine(cage_points: &[Vec3], n: usize) -> (Vec<Vec3>, Vec<f64>, Vec<Quad>) {
    let count = cage_points.len();
    let faces = cage(count, n);
    let edges = edge_ids(&faces, count);
    let first_face = count + edges.len();
    let total = first_face + faces.len();
    let mut refined = vec![DVec3::ZERO; total];
    let mut fans = vec![Fan::default(); count];
    let mut mask = vec![0.; total];
    mask[..4 * n].fill(1.);
    mask[count - 2..count].fill(1.);
    let mut quads = Vec::with_capacity(total - 2);
    let point = |i: usize| cage_points[i].as_dvec3();
    for (&[a, b], &id) in &edges {
        refined[id] = (point(a) + point(b)) * 0.25;
        mask[id] = (mask[a] + mask[b]) * 0.5;
    }
    for (i, mut face) in faces.into_iter().enumerate() {
        let centre = first_face + i;
        let triangle = face[0] == face[3];
        let m = if triangle { 3 } else { 4 };
        if triangle && face[0] == count - 2 {
            face.swap(1, 2)
        }
        let mut mean = DVec3::ZERO;
        for &v in &face[..m] {
            mean += point(v);
            mask[centre] += mask[v];
        }
        mean /= m as f64;
        mask[centre] /= m as f64;
        refined[centre] = mean;
        let mut indices = [0; 4];
        for j in 0..m {
            let a = face[j];
            let b = face[(j + 1) % m];
            let id = edges[&edge(a, b)];
            refined[id] += mean * 0.25;
            indices[j] = id;
            let fan = &mut fans[a];
            fan.adjacent += point(b);
            fan.opposite += mean;
            fan.count += 1.;
        }
        for j in 0..m {
            let mut quad = [face[j], indices[j], centre, indices[(j + m - 1) % m]];
            if !triangle {
                quad.rotate_right(j)
            }
            quads.push(quad);
        }
    }
    for (v, fan) in fans.into_iter().enumerate() {
        let n = fan.count;
        refined[v] = (point(v) * (n * (n - 2.)) + fan.adjacent + fan.opposite) / (n * n);
    }
    // Evaluate the limit position at the vertices of the all-quad mesh.
    let mut fans = vec![Fan::default(); total];
    for quad in &quads {
        for j in 0..4 {
            let fan = &mut fans[quad[j]];
            fan.adjacent += refined[quad[(j + 1) % 4]];
            fan.opposite += refined[quad[(j + 2) % 4]];
            fan.count += 1.;
        }
    }
    let points = refined
        .iter()
        .zip(fans)
        .map(|(&p, fan)| {
            let n = fan.count;
            ((n * n * p + 4. * fan.adjacent + fan.opposite) / (n * (n + 5.))).as_vec3()
        })
        .collect();
    (points, mask, quads)
}

// Reversing each source polygon preserves the first corner, reverses
// child face order about it and transposes each child quad. Caps were
// triangles, so each has three children instead of four.
pub(super) fn reflect_winding(quads: &mut [Quad], n: usize) {
    let (shaft, caps) = quads.split_at_mut(quads.len() - 2 * n * 3);
    for face in shaft.chunks_exact_mut(4) {
        face.swap(1, 3)
    }
    for face in caps.chunks_exact_mut(3) {
        face.swap(1, 2)
    }
    for quad in quads {
        quad.swap(1, 3)
    }
}

pub(super) fn triangulate(points: &[Vec3], quads: &[Quad]) -> Vec<[u32; 3]> {
    let mut out = Vec::with_capacity(2 * quads.len());
    for quad in quads {
        let [a, b, c, d] = quad.map(|i| i as u32);
        let [p, q, r, s] = quad.map(|i| points[i]);
        let diagonal = r - p;
        if (q - p).cross(diagonal).dot((s - p).cross(diagonal)) > 0. {
            out.extend([[a, b, d], [b, c, d]]);
        } else {
            out.extend([[a, b, c], [a, c, d]]);
        }
    }
    out
}
