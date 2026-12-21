//! One level of Catmull-Clark subdivision with limit positions for the
//! closed left radial loft. Its end fans have extraordinary vertices.

use crate::Surface;
use glam::DVec3;

fn faces(vertices: usize, width: usize) -> Vec<[usize; 4]> {
    let top = vertices - 2;
    let bottom = top + 1;
    let last = top - width;
    let mut faces = Vec::with_capacity(vertices + width - 2);
    for i in 0..width {
        let j = (i + 1) % width;
        // A triangle repeats the first vertex in the final slot.
        faces.push([top, i, j, top]);
        for k in (0..last).step_by(width) {
            faces.push([k + i, k + i + width, k + j + width, k + j]);
        }
        faces.push([bottom, last + j, last + i, bottom]);
    }
    faces
}

fn corners(f: &[usize; 4]) -> &[usize] {
    if f[0] == f[3] { &f[..3] } else { f }
}

// Preserve the source mesh's eight edge lists, each in first encounter
// order. This loft has a dense key for every edge, so no hash table is
// needed. The three spans hold ring edges, longitudinal edges and spokes.
struct Edges {
    ids: Vec<usize>,
    width: usize,
    top: usize,
}

impl Edges {
    fn key(&self, a: usize, b: usize) -> usize {
        let (lo, hi) = (a.min(b), a.max(b));
        if hi >= self.top {
            2 * self.top - self.width + (hi - self.top) * self.width + lo % self.width
        } else if hi - lo == self.width {
            self.top + lo
        } else if hi - lo == 1 {
            lo
        } else {
            // The closing edge runs from the final sample back to the first.
            hi
        }
    }

    fn id(&self, a: usize, b: usize) -> usize {
        self.ids[self.key(a, b)]
    }

    fn new(faces: &[[usize; 4]], offset: usize, width: usize) -> Self {
        let top = offset - 2;
        let mut edges = Self {
            ids: vec![usize::MAX; 2 * top + width],
            width,
            top,
        };
        let mut count = [0; 8];
        for face in faces {
            let f = corners(face);
            let mut prev = f[f.len() - 1];
            for &v in f {
                let key = edges.key(prev, v);
                let bucket = prev.min(v) % 8;
                if edges.ids[key] == usize::MAX {
                    edges.ids[key] = 8 * count[bucket] + bucket;
                    count[bucket] += 1;
                }
                prev = v;
            }
        }
        let mut start = offset;
        for n in &mut count {
            let end = start + *n;
            *n = start;
            start = end;
        }
        for id in &mut edges.ids {
            *id = count[*id % 8] + *id / 8;
        }
        edges
    }
}

pub(super) fn surface(hull: Vec<[f64; 3]>, width: usize) -> Surface {
    let points: Vec<_> = hull
        .into_iter()
        .map(|p| DVec3::from_array(p.map(|x| x as f32 as f64)))
        .collect();
    let faces = faces(points.len(), width);
    let edges = Edges::new(&faces, points.len(), width);
    let face_start = points.len() + edges.ids.len();
    let mut refined = vec![DVec3::ZERO; face_start + faces.len()];
    let mut degree = vec![0u32; points.len()];
    let mut quads = Vec::with_capacity(2 * edges.ids.len());

    for (idx, face) in faces.iter().enumerate() {
        let f = corners(face);
        let n = f.len();
        let center = face_start + idx;
        let p = f.iter().map(|&v| points[v]).sum::<DVec3>() / n as f64;
        refined[center] = p;
        for (i, &a) in f.iter().enumerate() {
            let b = f[(i + 1) % n];
            let outgoing = edges.id(a, b);
            let incoming = edges.id(a, f[(i + n - 1) % n]);
            degree[a] += 1;
            refined[a] += p + points[b];
            // Each oriented edge contributes its start point and face once.
            refined[outgoing] += (points[a] + p) / 4.;
            let mut quad = [a, outgoing, center, incoming];
            if n == 4 {
                quad.rotate_right(i);
            }
            quads.push(quad);
        }
    }
    for (i, &d) in degree.iter().enumerate() {
        let n = f64::from(d);
        refined[i] = (refined[i] / n + (n - 2.) * points[i]) / n;
    }

    // At a vertex of valence n on the all-quad refinement the limit
    // stencil weights are n² at the centre, 4 on edges and 1 across faces.
    let mut limit = vec![DVec3::ZERO; refined.len()];
    degree.resize(refined.len(), 0);
    degree.fill(0);
    let mut triangles = Vec::with_capacity(2 * quads.len());
    for q in quads {
        for i in 0..4 {
            let v = q[i];
            degree[v] += 1;
            limit[v] += 4. * refined[q[(i + 1) % 4]] + refined[q[(i + 2) % 4]];
        }
        let [a, b, c, d] = q.map(|v| v as u32);
        triangles.extend([[a, b, c], [a, c, d]]);
    }
    let mut vertices: Vec<_> = limit
        .into_iter()
        .enumerate()
        .map(|(i, sum)| {
            let n = f64::from(degree[i]);
            let p = (n * n * refined[i] + sum) / (n * (n + 5.));
            super::canonical(p.to_array(), true)
        })
        .collect();
    let to_vertex = |p: glam::Vec3| super::canonical(p.as_dvec3().to_array(), true);
    for distal in [false, true] {
        let fan = super::fan::Fan::new(&points, width, distal);
        let pole = points.len() - 2 + usize::from(distal);
        vertices[pole] = to_vertex(fan.pole());
        let stride = faces.len() / width;
        for i in 0..width {
            let id = i * stride + if distal { stride - 1 } else { 0 };
            let (spoke, center) = fan.sample(i);
            vertices[edges.id(pole, faces[id][1])] = to_vertex(spoke);
            vertices[face_start + id] = to_vertex(center);
        }
    }
    Surface {
        vertices,
        triangles,
    }
}
