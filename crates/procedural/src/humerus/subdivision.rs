//! Level-one Catmull-Clark surface on the closed triangular humerus mesh.
//! Evaluate regular bicubic patches after two refinements. At extraordinary
//! points use the three-level limit mask. Compose in single precision on
//! the original controls before multiplying by millimetre coordinates.
//! This matters because the evaluated positions drive another edge collapse.

use crate::Surface;
use glam::Vec3;
use std::collections::HashMap;

// Preserve the order in which a control first contributes to a mask.
#[derive(Default)]
struct Mask(Vec<(u32, f32)>);

impl Mask {
    fn add(&mut self, id: u32, weight: f32) {
        if let Some((_, x)) = self.0.iter_mut().find(|(i, _)| *i == id) {
            *x += weight;
        } else {
            self.0.push((id, weight));
        }
    }

    fn accumulate(&mut self, m: &Self, factor: f32) {
        for &(i, w) in &m.0 {
            self.add(i, w * factor);
        }
    }

    fn average(vals: [&Self; 4]) -> Self {
        let mut m = Self::default();
        for x in vals {
            m.accumulate(x, 0.25);
        }
        m
    }

    fn relax<'a>(
        v: &Self,
        faces: impl ExactSizeIterator<Item = &'a Self>,
        neighbours: impl Iterator<Item = &'a Self>,
    ) -> Self {
        let n = faces.len() as f32;
        let mut m = Self::default();
        for x in faces.chain(neighbours) {
            m.accumulate(x, 1. / (n * n));
        }
        m.accumulate(v, (n - 2.) / n);
        m
    }

    fn eval(&self, points: &[[f32; 3]]) -> Vec3 {
        let mut p = Vec3::ZERO;
        for &(id, w) in &self.0 {
            p += Vec3::from(points[id as usize]) * w;
        }
        p
    }
}

fn next(i: usize) -> usize {
    i / 3 * 3 + (i + 1) % 3
}

fn prev(i: usize) -> usize {
    i / 3 * 3 + (i + 2) % 3
}

// One quad per directed triangle edge. For the corner at A, the quad
// runs from A to the midpoint of AB, the face centre and midpoint of CA.
// The twin is the corner for BA. Store the first encounter of each
// vertex and edge to fix the evaluation order at shared patch boundaries.
struct Topology {
    quads: Vec<[u32; 4]>,
    twin: Vec<usize>,
    first: Vec<usize>,
    spokes: Vec<usize>,
}

impl Topology {
    fn new(mesh: &Surface, edges: &[[u32; 2]]) -> Self {
        let nv = mesh.vertices.len();
        let nf = mesh.triangles.len();
        let ne = edges.len();
        let first_face = nv + ne;
        let key = |a: u32, b: u32| (a.min(b), a.max(b));
        let ids: HashMap<_, _> = edges
            .iter()
            .enumerate()
            .map(|(i, &[a, b])| (key(a, b), i))
            .collect();
        let mut first = vec![usize::MAX; nv];
        let mut spokes = vec![usize::MAX; ne];
        let mut twin = vec![usize::MAX; 3 * nf];
        let mut quads = Vec::with_capacity(3 * nf);
        for (i, t) in mesh.triangles.iter().enumerate() {
            let sides: [_; 3] = std::array::from_fn(|j| ids[&key(t[j], t[(j + 1) % 3])]);
            for (j, &a) in t.iter().enumerate() {
                let q = quads.len();
                let e = sides[j];
                first[a as usize] = first[a as usize].min(q);
                if spokes[e] == usize::MAX {
                    spokes[e] = q;
                } else {
                    twin[q] = spokes[e];
                    twin[spokes[e]] = q;
                }
                quads.push([
                    a,
                    (nv + e) as u32,
                    (first_face + i) as u32,
                    (nv + sides[(j + 2) % 3]) as u32,
                ]);
            }
        }
        Self {
            quads,
            twin,
            first,
            spokes,
        }
    }

    fn fan(&self, v: usize) -> Vec<usize> {
        let mut q = self.first[v];
        let mut faces = Vec::with_capacity(8);
        loop {
            faces.push(q);
            q = self.twin[prev(q)];
            if q == self.first[v] {
                break;
            }
        }
        faces
    }

    fn refine(&self, mesh: &Surface) -> Vec<Mask> {
        let nv = self.first.len();
        let start = nv + self.spokes.len();
        let mut level: Vec<Mask> = (0..start + mesh.triangles.len())
            .map(|_| Mask::default())
            .collect();
        for (f, t) in mesh.triangles.iter().enumerate() {
            for &v in t {
                level[start + f].add(v, 1. / 3.);
            }
        }
        for (e, &q) in self.spokes.iter().enumerate() {
            let mut mask = Mask::default();
            mask.add(self.quads[q][0], 0.25);
            mask.add(self.quads[next(q)][0], 0.25);
            mask.accumulate(&level[start + q / 3], 0.25);
            mask.accumulate(&level[start + self.twin[q] / 3], 0.25);
            level[nv + e] = mask;
        }
        for v in 0..nv {
            let fan = self.fan(v);
            let n = fan.len() as f32;
            let mut mask = Mask::default();
            for &q in &fan {
                mask.accumulate(&level[start + q / 3], 1. / (n * n));
            }
            for &q in &fan {
                mask.add(self.quads[next(q)][0], 1. / (n * n));
            }
            mask.add(v as u32, (n - 2.) / n);
            level[v] = mask;
        }
        level
    }
}

// The incident quads around a refined point, in winding order. The i-th
// face lies between the i-th and following outgoing edges.
struct Ring<'a> {
    centre: Mask,
    radial: Vec<Mask>,
    diagonal: Vec<&'a Mask>,
}

impl Ring<'_> {
    // The bicubic basis at a knot is the tensor product of [1,4,1]/6.
    // Keep the ordering of the first incident patch for the f32 sums.
    fn regular(&self, points: &[[f32; 3]]) -> Vec3 {
        let r = &self.radial;
        let d = &self.diagonal;
        let grid = [
            d[2],
            &r[3],
            d[3],
            &r[2],
            &self.centre,
            &r[0],
            d[1],
            &r[1],
            d[0],
        ];
        let coeff = [1_f32 / 6., 4. / 6., 1. / 6.];
        let mut p = Vec3::ZERO;
        for (i, m) in grid.iter().enumerate() {
            p += m.eval(points) * (coeff[i / 3] * coeff[i % 3]);
        }
        p
    }

    // Refine the local ring once more. The limit mask on the new quad
    // mesh has relative weights n^2 at the centre, 4 at each edge point,
    // and 1 at each diagonal. Accumulate edge and face pairs in fan order.
    fn extraordinary(&self, qs: &[usize], is_face: bool) -> Mask {
        let n = qs.len();
        let mut faces = Vec::with_capacity(n);
        for i in 0..n {
            let mut q = [
                &self.centre,
                &self.radial[i],
                self.diagonal[i],
                &self.radial[(i + 1) % n],
            ];
            if is_face {
                q.rotate_left(2);
            }
            faces.push(Mask::average(q));
        }
        let centre = Mask::relax(&self.centre, faces.iter(), self.radial.iter());
        let degree = n as f32;
        let mut limit = Mask::default();
        limit.accumulate(&centre, degree / (degree + 5.));
        let w = 1. / (degree * (degree + 5.));
        for i in 0..n {
            let j = (i + n - 1) % n;
            let [a, b] = if is_face || qs[j] < qs[i] {
                [j, i]
            } else {
                [i, j]
            };
            let edge = Mask::average([&self.radial[i], &self.centre, &faces[a], &faces[b]]);
            limit.accumulate(&edge, 4. * w);
            limit.accumulate(&faces[i], w);
        }
        limit
    }
}

struct Refined<'a> {
    topo: &'a Topology,
    points: &'a [[f32; 3]],
    level: Vec<Mask>,
    centres: Vec<Mask>,
}

impl<'a> Refined<'a> {
    fn new(topo: &'a Topology, mesh: &'a Surface) -> Self {
        let level = topo.refine(mesh);
        let centres = topo
            .quads
            .iter()
            .map(|q| Mask::average(q.map(|v| &level[v as usize])))
            .collect();
        Self {
            topo,
            points: &mesh.vertices,
            level,
            centres,
        }
    }

    fn endpoint(&self, qs: &[usize], is_face: bool) -> Vec3 {
        let n = qs.len();
        let corner = if is_face { 2 } else { 0 };
        let centre = &self.level[self.topo.quads[qs[0]][corner] as usize];
        let edge = |q: usize| &self.level[self.topo.quads[q][corner + 1] as usize];
        let diagonal: Vec<_> = qs.iter().map(|&q| &self.centres[q]).collect();
        let mut radial = Vec::with_capacity(n);
        for (i, &q) in qs.iter().enumerate() {
            let k = qs[(i + n - 1) % n];
            let values = if is_face {
                [centre, edge(q), &self.centres[k], &self.centres[q]]
            } else {
                [
                    edge(q),
                    centre,
                    &self.centres[q.min(k)],
                    &self.centres[q.max(k)],
                ]
            };
            radial.push(Mask::average(values));
        }
        let centre = Mask::relax(
            centre,
            diagonal.iter().copied(),
            qs.iter().copied().map(edge),
        );
        let ring = Ring {
            centre,
            radial,
            diagonal,
        };
        if n == 4 {
            ring.regular(self.points)
        } else {
            ring.extraordinary(qs, is_face).eval(self.points)
        }
    }

    fn midpoint(&self, q: usize) -> Vec3 {
        let t = self.topo.twin[q];
        let [a, m, f, _] = self.topo.quads[q].map(|v| &self.level[v as usize]);
        let [b, _, g, _] = self.topo.quads[t].map(|v| &self.level[v as usize]);
        let diagonal: Vec<_> = [next(q), q, next(t), t]
            .iter()
            .map(|&i| &self.centres[i])
            .collect();
        let radial = vec![
            Mask::average([m, b, diagonal[0], diagonal[3]]),
            Mask::average([f, m, diagonal[1], diagonal[0]]),
            Mask::average([m, a, diagonal[1], diagonal[2]]),
            Mask::average([g, m, diagonal[3], diagonal[2]]),
        ];
        let centre = Mask::relax(m, diagonal.iter().copied(), [b, f, a, g].into_iter());
        Ring {
            centre,
            radial,
            diagonal,
        }
        .regular(self.points)
    }
}

pub(super) struct Subdivision {
    pub vertices: Vec<[f32; 3]>,
    pub quads: Vec<[u32; 4]>,
    pub edges: Vec<[u32; 2]>,
}

pub(super) fn refine(mesh: Surface, edges: Vec<[u32; 2]>) -> Subdivision {
    let topo = Topology::new(&mesh, &edges);
    let masks = Refined::new(&topo, &mesh);
    let nv = mesh.vertices.len();
    let mut vertices = Vec::with_capacity(masks.level.len());
    for v in 0..nv {
        vertices.push(masks.endpoint(&topo.fan(v), false).to_array());
    }
    for &q in &topo.spokes {
        vertices.push(masks.midpoint(q).to_array());
    }
    for i in (0..topo.quads.len()).step_by(3) {
        vertices.push(masks.endpoint(&[i, i + 1, i + 2], true).to_array());
    }
    let mut split = Vec::with_capacity(edges.len() * 4);
    for (i, [a, b]) in edges.into_iter().enumerate() {
        let m = (nv + i) as u32;
        split.extend([[a, m], [m, b]]);
    }
    split.extend(topo.quads.iter().map(|&[_, m, f, _]| [m, f]));
    Subdivision {
        vertices,
        quads: topo.quads,
        edges: split,
    }
}
