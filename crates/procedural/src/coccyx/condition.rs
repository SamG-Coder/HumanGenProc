//! Reorient diagonals to reduce the dihedral angle, then smooth the
//! remaining tight corners. A rotation affects the four surrounding
//! edges. Visit candidates in descending order of improvement.
use crate::{Surface, decimate::Queue};
use glam::Vec3;
use std::collections::{HashMap, HashSet};

type Pair = [u32; 2];

fn pair(a: u32, b: u32) -> Pair {
    [a.min(b), a.max(b)]
}

fn normal(a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    (a - b).cross(b - c).normalize_or_zero()
}

fn angle(a: Vec3, b: Vec3) -> f32 {
    // Preserve precision on the nearly flat faces at the plate.
    let angle_from_chord = |v: Vec3| 2. * (f64::from(v.length() * 0.5).min(1.).asin() as f32);
    if a.dot(b) >= 0. {
        angle_from_chord(a - b)
    } else {
        std::f32::consts::PI - angle_from_chord(a + b)
    }
}

fn cost([a, b, c, d]: [Vec3; 4]) -> f32 {
    let left = normal(a, b, c);
    let right = normal(a, c, d);
    if left == Vec3::ZERO || right == Vec3::ZERO {
        return f32::MAX;
    }
    angle(left, right) - angle(normal(b, c, d), normal(b, d, a))
}

#[derive(Clone, Copy)]
struct Edge {
    ends: Pair,
    // The more recently attached face determines the orientation of
    // the next split and therefore the winding of the replacement.
    faces: [usize; 2],
    slot: usize,
}

impl Edge {
    fn attach(&mut self, f: usize) {
        self.faces = [f, self.faces[0]];
    }

    fn replace(&mut self, old: usize, new: usize) {
        let [a, b] = self.faces;
        self.faces = [new, if a == old { b } else { a }];
    }
}

struct Topology {
    edges: Vec<Edge>,
    ids: HashMap<Pair, usize>,
    rings: Vec<Vec<u32>>,
    seen: HashSet<(usize, Pair, Pair)>,
    queue: Queue,
    spare_face: usize,
    spare_edge: usize,
}

impl Topology {
    fn new(mesh: &Surface, ordered: &[Pair]) -> Self {
        let mut rings = vec![Vec::new(); mesh.vertices.len()];
        let mut ids = HashMap::with_capacity(ordered.len());
        let mut edges = Vec::with_capacity(ordered.len());
        for (i, &[a, b]) in ordered.iter().enumerate() {
            ids.insert(pair(a, b), i);
            edges.push(Edge {
                ends: [a, b],
                faces: [usize::MAX; 2],
                slot: i,
            });
            rings[a as usize].push(b);
            rings[b as usize].push(a);
        }
        for (i, &[a, b, c]) in mesh.triangles.iter().enumerate() {
            for ends in [pair(a, b), pair(b, c), pair(c, a)] {
                edges[ids[&ends]].attach(i);
            }
        }
        let mut topology = Self {
            edges,
            ids,
            rings,
            seen: HashSet::new(),
            queue: Queue::new(ordered.len()),
            spare_face: mesh.triangles.len(),
            spare_edge: ordered.len(),
        };
        for i in 0..ordered.len() {
            topology.refresh(mesh, i);
        }
        topology
    }

    // In boundary order a,b,c,d the current diagonal runs from b to d.
    fn boundary(&self, mesh: &Surface, i: usize) -> [u32; 4] {
        let Edge {
            ends,
            faces: [f, g],
            ..
        } = self.edges[i];
        let first = mesh.triangles[f];
        let j = first.iter().position(|a| !ends.contains(a)).unwrap();
        let c = *mesh.triangles[g]
            .iter()
            .find(|a| !ends.contains(a))
            .unwrap();
        [first[j], first[(j + 1) % 3], c, first[(j + 2) % 3]]
    }

    fn refresh(&mut self, mesh: &Surface, i: usize) {
        self.queue.remove(i as u32);
        let boundary = self.boundary(mesh, i);
        let [a, b, c, d] = boundary;
        if self.seen.contains(&(i, pair(a, c), pair(b, d))) {
            return;
        }
        let delta = cost(boundary.map(|v| Vec3::from(mesh.vertices[v as usize])));
        if delta < 0. {
            self.queue.set(i as u32, delta);
        }
    }

    fn rotate(&mut self, mesh: &mut Surface, i: usize) {
        let [a, b, c, d] = self.boundary(mesh, i);
        let next = pair(a, c);
        if self.ids.contains_key(&next) {
            return;
        }
        let old = pair(b, d);
        self.seen.insert((i, next, old));
        self.ids.remove(&old);
        self.ids.insert(next, i);
        self.rings[b as usize].retain(|&v| v != d);
        self.rings[d as usize].retain(|&v| v != b);
        self.rings[a as usize].push(c);
        self.rings[c as usize].push(a);

        // Joining the two triangles consumes a free face before the
        // originals are released. Splitting the quad then reuses the
        // second released face. The old edge slot becomes the next free
        // edge slot, independently of its logical priority queue ID.
        let Edge {
            faces: [f, g],
            slot,
            ..
        } = self.edges[i];
        let h = self.spare_face;
        self.edges[i] = Edge {
            ends: [a, c],
            faces: [g, h],
            slot: self.spare_edge,
        };
        self.spare_edge = slot;
        self.spare_face = f;
        mesh.triangles[h] = [a, b, c];
        mesh.triangles[g] = [d, a, c];

        for (border, from, to) in [
            (pair(c, d), g, g),
            (pair(d, a), f, g),
            (pair(a, b), f, h),
            (pair(b, c), g, h),
        ] {
            let j = self.ids[&border];
            self.edges[j].replace(from, to);
            self.refresh(mesh, j);
        }
    }

    fn beautify(&mut self, mesh: &mut Surface) {
        mesh.triangles.push([0; 3]);
        while let Some(i) = self.queue.next() {
            self.rotate(mesh, i as usize);
        }
    }

    // In each pass smooth every corner of both faces incident to a
    // sharp edge. Preserve the incident edge order for float summation.
    fn smooth(&self, mesh: &mut Surface) {
        let mut marked = vec![false; mesh.vertices.len()];
        for _ in 0..6 {
            let face_normals: Vec<_> = mesh
                .triangles
                .iter()
                .map(|face| {
                    let [a, b, c] = face.map(|i| Vec3::from(mesh.vertices[i as usize]));
                    normal(a, b, c)
                })
                .collect();
            marked.fill(false);
            for edge in &self.edges {
                let [a, b] = edge.faces;
                if angle(face_normals[a], face_normals[b]) > 0.57 {
                    for face in [a, b] {
                        for v in mesh.triangles[face] {
                            marked[v as usize] = true;
                        }
                    }
                }
            }
            if !marked.contains(&true) {
                break;
            }
            let mut next = mesh.vertices.clone();
            for (i, ring) in self.rings.iter().enumerate().filter(|(i, _)| marked[*i]) {
                let sum: Vec3 = ring
                    .iter()
                    .map(|&v| Vec3::from(mesh.vertices[v as usize]))
                    .sum();
                let mean = sum * (1. / ring.len() as f32);
                next[i] = Vec3::from(mesh.vertices[i]).lerp(mean, 0.53).to_array();
            }
            mesh.vertices = next;
        }
    }

    fn finish(self, mesh: &mut Surface, ordered: &mut [Pair]) {
        mesh.triangles.remove(self.spare_face);
        for edge in self.edges {
            let i = edge.slot - usize::from(edge.slot > self.spare_edge);
            ordered[i] = edge.ends;
        }
    }
}

pub(super) fn apply(mesh: &mut Surface, edges: &mut [Pair]) {
    let mut topology = Topology::new(mesh, edges);
    topology.beautify(mesh);
    topology.smooth(mesh);
    topology.finish(mesh, edges);
}
