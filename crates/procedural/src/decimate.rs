//! Deterministic, unweighted quadric edge collapse for PSN511 meshes.
//!
//! Keep the input coordinates in the recipe's original units, normally
//! millimetres. Optimisation is in double precision, while the mutable
//! surface, priority keys and triangle orientation checks use floats.
//! Inputs use dense zero-based indices and consistently wound faces.
//! There is no symmetry pass or vertex-group weighting.

use crate::{Surface, voxel};
use glam::{DVec3, Vec3};

mod metric;
mod polygons;
mod queue;

use metric::{Quadric, unit};
pub(crate) use queue::Queue;

const NONE: u32 = u32::MAX;

/// Simplify a triangle surface to a fraction of its triangle count.
/// A manifold contraction removes two triangles at once, so the result
/// can undershoot an odd target. Local topology checks may also stop it early.
pub fn collapse(surface: Surface, ratio: f32) -> Surface {
    if surface.triangles.len() <= 3 || ratio >= 1. {
        return surface;
    }
    let edges = voxel::edges(&surface.triangles);
    collapse_with_edges(surface, edges, ratio).0
}

/// As [collapse], retaining the caller's edge order for later modifiers.
/// Supply each edge once, in the orientation from the modelling step.
pub fn collapse_with_edges(
    surface: Surface,
    edges: Vec<[u32; 2]>,
    ratio: f32,
) -> (Surface, Vec<[u32; 2]>) {
    if surface.triangles.len() <= 3 || ratio >= 1. {
        return (surface, edges);
    }
    let mut mesh = Mesh::new(surface.vertices, surface.triangles, edges, &[]);
    mesh.reduce(ratio);
    let (surface, _, edges) = mesh.finish(false, true);
    (surface, edges)
}

/// Split quads for an explicit triangulation step. The caller supplies
/// the original ordered edges, to which the new diagonals are appended.
pub fn triangulate(
    vertices: &[[f32; 3]],
    quads: &[[u32; 4]],
    edges: &mut Vec<[u32; 2]>,
) -> Vec<[u32; 3]> {
    let mut triangles = vec![[0; 3]; quads.len() * 2];
    edges.reserve(quads.len());
    for (i, &quad) in quads.iter().enumerate() {
        let [base, extra] = polygons::split(vertices, quad);
        triangles[i] = base;
        triangles[i + quads.len()] = extra;
        edges.push([base[1], base[0]]);
    }
    triangles
}

/// Simplify a quad mesh, returning an output polygon ID per triangle.
/// Set `triangulate` to leave the surface triangulated. Otherwise the
/// surviving pairs of triangles are rejoined where a convex quad remains.
pub fn collapse_quads(
    vertices: Vec<[f32; 3]>,
    quads: Vec<[u32; 4]>,
    ratio: f32,
    triangulate: bool,
) -> (Surface, Vec<u32>) {
    if quads.len() <= 3 || ratio >= 1. {
        return surface_from_faces(vertices, quads);
    }
    let edges = voxel::edges(&quads);
    collapse_quads_with_edges(vertices, quads, edges, ratio, triangulate)
}

/// Variant of [collapse_quads] for meshes with an existing edge order.
pub fn collapse_quads_with_edges(
    vertices: Vec<[f32; 3]>,
    quads: Vec<[u32; 4]>,
    edges: Vec<[u32; 2]>,
    ratio: f32,
    triangulate: bool,
) -> (Surface, Vec<u32>) {
    if quads.len() <= 3 || ratio >= 1. {
        return surface_from_faces(vertices, quads);
    }
    let mesh = Mesh::reduce_quads(vertices, &quads, edges, ratio);
    let (surface, ids, _) = mesh.finish(!triangulate, false);
    (surface, ids)
}

/// Return the simplified polygons and their edges in modifier order.
/// A subsequent smooth pass must ignore the display triangulation of
/// rejoined quads and traverse the original surviving edges in order.
pub fn collapse_quads_retain_edges(
    vertices: Vec<[f32; 3]>,
    quads: Vec<[u32; 4]>,
    edges: Vec<[u32; 2]>,
    ratio: f32,
) -> (Surface, Vec<u32>, Vec<[u32; 2]>) {
    if quads.len() <= 3 || ratio >= 1. {
        let (surface, ids) = surface_from_faces(vertices, quads);
        return (surface, ids, edges);
    }
    Mesh::reduce_quads(vertices, &quads, edges, ratio).finish(true, true)
}

/// Simplify a quad mesh with the triangulate option enabled, retaining
/// all surviving diagonals in edge order for subsequent smoothing.
pub fn collapse_quads_triangulated(
    vertices: Vec<[f32; 3]>,
    quads: Vec<[u32; 4]>,
    edges: Vec<[u32; 2]>,
    ratio: f32,
) -> (Surface, Vec<[u32; 2]>) {
    if quads.len() <= 3 || ratio >= 1. {
        return (surface_from_faces(vertices, quads).0, edges);
    }
    let mesh = Mesh::reduce_quads(vertices, &quads, edges, ratio);
    let (surface, _, edges) = mesh.finish(false, true);
    (surface, edges)
}

#[derive(Default)]
struct Vertex {
    position: Vec3,
    normal: Vec3,
    quadric: Quadric,
    edges: Vec<u32>,
    removed: bool,
}

impl Vertex {
    fn target(&self, other: &Self) -> DVec3 {
        (self.quadric + other.quadric).minimum(self.position, other.position)
    }

    fn cost(&self, other: &Self) -> f32 {
        let target = self.target(other);
        let error = (self.quadric.distance_squared(target) + other.quadric.distance_squared(target))
            .abs() as f32;
        if error < 1e-12 {
            let length_squared = self.position.distance_squared(other.position);
            -self.normal.dot(other.normal).abs() / length_squared.max(f32::EPSILON) - error
        } else {
            error
        }
    }

    fn absorb(&mut self, other: &Self, at: Vec3) {
        let d = other.position - self.position;
        let t = if d.abs().max_element() <= f32::EPSILON {
            0.5
        } else {
            d.dot(at - self.position) / d.length_squared()
        };
        self.normal = unit(self.normal * (1. - t) + other.normal * t);
        self.position = at;
        self.quadric = self.quadric + other.quadric;
    }
}

#[derive(Clone, Copy)]
struct Edge {
    ends: [u32; 2],
    // Most recent incident face first. Non-manifold edges freeze both
    // endpoints and therefore need only a count beyond the first pair.
    faces: [u32; 2],
    count: u32,
}

impl Edge {
    fn other(self, v: u32) -> u32 {
        if self.ends[0] == v {
            self.ends[1]
        } else {
            self.ends[0]
        }
    }

    fn attach(&mut self, face: u32) {
        self.faces = [face, self.faces[0]];
        self.count += 1;
    }

    fn detach(&mut self, face: u32) {
        if self.faces[0] == face {
            self.faces[0] = self.faces[1];
        }
        self.faces[1] = NONE;
        self.count -= 1;
    }
}

#[derive(Clone, Copy)]
struct Face {
    corners: [u32; 3],
    // Edge i runs from corner i to corner (i + 1) modulo three.
    edges: [u32; 3],
}

impl Face {
    fn index(self, v: u32) -> usize {
        if self.corners[0] == v {
            0
        } else if self.corners[1] == v {
            1
        } else {
            2
        }
    }
}

struct Mesh {
    vertices: Vec<Vertex>,
    edges: Vec<Edge>,
    faces: Vec<Face>,
    queue: Queue,
    last_free: u32,
    remaining: usize,
}

impl Mesh {
    fn reduce_quads(
        vertices: Vec<[f32; 3]>,
        quads: &[[u32; 4]],
        mut edges: Vec<[u32; 2]>,
        ratio: f32,
    ) -> Self {
        let triangles = triangulate(&vertices, quads, &mut edges);
        let mut mesh = Mesh::new(vertices, triangles, edges, quads);
        mesh.reduce(ratio);
        mesh
    }

    fn new(
        positions: Vec<[f32; 3]>,
        tris: Vec<[u32; 3]>,
        pairs: Vec<[u32; 2]>,
        quads: &[[u32; 4]],
    ) -> Self {
        let mut vertices: Vec<_> = positions
            .into_iter()
            .map(|v| Vertex {
                position: Vec3::from(v),
                edges: Vec::with_capacity(6),
                ..Vertex::default()
            })
            .collect();
        let mut edges = Vec::with_capacity(pairs.len());
        for ends in pairs {
            for &v in &ends {
                vertices[v as usize].edges.push(edges.len() as u32);
            }
            edges.push(Edge {
                ends,
                faces: [NONE; 2],
                count: 0,
            });
        }

        let mut faces = Vec::with_capacity(tris.len());
        let mut normals = Vec::with_capacity(tris.len());
        for (i, corners) in tris.into_iter().enumerate() {
            let sides = std::array::from_fn(|k| {
                let a = corners[k];
                let b = corners[(k + 1) % 3];
                let &edge = vertices[a as usize]
                    .edges
                    .iter()
                    .find(|&&e| edges[e as usize].other(a) == b)
                    .expect("missing edge for triangle");
                edge
            });
            faces.push(Face {
                corners,
                edges: sides,
            });
            // The mesh stores the first triangle of every split in the
            // second half of the array. Attach in creation order so that
            // the newest incident triangle is removed first at collapse.
            if i >= quads.len() {
                for e in sides {
                    edges[e as usize].attach(i as u32);
                }
                if !quads.is_empty() {
                    let original = i - quads.len();
                    for e in faces[original].edges {
                        edges[e as usize].attach(original as u32);
                    }
                }
            }
            let points = corners.map(|v| vertices[v as usize].position);
            // A temporary split keeps the quad's normal in its original
            // slot. The added triangle gets its own geometric normal.
            let n = if let Some(&quad) = quads.get(i) {
                let normal = polygons::quad_normal(quad.map(|v| vertices[v as usize].position));
                accumulate_normal(&mut vertices, quad, normal);
                normal
            } else {
                let normal = polygons::normal(points);
                if quads.is_empty() {
                    accumulate_normal(&mut vertices, corners, normal);
                }
                normal
            };
            normals.push(n);
            let centre = (points[0] + points[1] + points[2]) * (1. / 3.);
            let plane = Quadric::plane(n.as_dvec3(), centre, 1.);
            for v in corners {
                let node = &mut vertices[v as usize];
                node.quadric = node.quadric + plane;
            }
        }

        let mut queue = Queue::new(edges.len());
        for edge in &edges {
            if edge.count != 1 {
                continue;
            }
            let [a, b] = edge.ends.map(|v| vertices[v as usize].position);
            let axis = (b - a).cross(normals[edge.faces[0] as usize]).as_dvec3();
            let length = axis.length();
            if length > f64::from(f32::EPSILON) {
                let plane = Quadric::plane(axis * length.recip(), (a + b) * 0.5, 100.);
                for v in edge.ends {
                    let node = &mut vertices[v as usize];
                    node.quadric = node.quadric + plane;
                }
            }
        }
        for node in &mut vertices {
            node.normal = direction(node.normal);
        }
        for (id, edge) in edges.iter().enumerate() {
            if matches!(edge.count, 1 | 2) {
                let [a, b] = edge.ends.map(|v| &vertices[v as usize]);
                queue.set(id as u32, a.cost(b));
            }
        }
        Self {
            vertices,
            edges,
            remaining: faces.len(),
            faces,
            queue,
            last_free: NONE,
        }
    }

    fn reduce(&mut self, ratio: f32) {
        let target = (ratio * self.remaining as f32) as usize;
        while self.remaining > target {
            let Some(id) = self.queue.next() else { break };
            let edge = self.edges[id as usize];
            let [a, b] = edge.ends.map(|v| &self.vertices[v as usize]);
            let at = a.target(b).as_vec3();
            if self.valid(edge, at) {
                self.contract(id, at);
            } else {
                // Changing a neighbour may make this edge admissible again.
                self.queue.set(id, f32::MAX);
            }
        }
    }

    fn valid(&self, edge: Edge, at: Vec3) -> bool {
        let [a, b] = edge.ends;
        let mut opposite = [NONE; 2];
        for (k, f) in edge.faces.into_iter().enumerate() {
            if f != NONE {
                let corners = self.faces[f as usize].corners;
                opposite[k] = corners
                    .into_iter()
                    .find(|&v| v != a && v != b)
                    .unwrap_or(NONE);
            }
        }
        if opposite[0] == NONE || opposite[0] == opposite[1] || !at.is_finite() {
            return false;
        }
        // The two links may only intersect at the opposite corners of
        // the disappearing triangles. Additional intersections create
        // duplicate edges or pinch two sheets of the surface together.
        let node = &self.vertices[a as usize];
        for &id in &self.vertices[b as usize].edges {
            let v = self.edges[id as usize].other(b);
            if !opposite.contains(&v)
                && node
                    .edges
                    .iter()
                    .any(|&e| self.edges[e as usize].other(a) == v)
            {
                return false;
            }
        }
        for v in [a, b] {
            let node = &self.vertices[v as usize];
            for &id in &node.edges {
                let side = self.edges[id as usize];
                if !(1..=2).contains(&side.count) {
                    return false;
                }
                for f in side.faces {
                    if f == NONE || edge.faces.contains(&f) {
                        continue;
                    }
                    let face = self.faces[f as usize];
                    let k = face.index(v);
                    if face.edges[k] != id {
                        continue;
                    }
                    let p = self.vertices[face.corners[(k + 2) % 3] as usize].position;
                    let q = self.vertices[face.corners[(k + 1) % 3] as usize].position;
                    let base = p - q;
                    let before = base.cross(p - node.position);
                    let after = base.cross(p - at);
                    // Reject flips, including intermediate steps through
                    // very thin triangles that would allow a later flip.
                    if before.dot(after)
                        <= 0.01 * (before.length_squared() + after.length_squared())
                    {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn contract(&mut self, id: u32, at: Vec3) {
        let edge = self.edges[id as usize];
        let [keep, remove] = edge.ends;
        let mut duplicates = [(NONE, NONE); 2];
        for (k, f) in edge.faces.into_iter().enumerate() {
            if f == NONE {
                continue;
            }
            let face = self.faces[f as usize];
            for side in face.edges {
                let e = &mut self.edges[side as usize];
                e.detach(f);
                if side != id {
                    if e.ends.contains(&remove) {
                        duplicates[k].0 = side;
                    } else {
                        duplicates[k].1 = side;
                    }
                }
            }
            self.faces[f as usize].corners = [NONE; 3];
            self.last_free = f;
            self.remaining -= 1;
        }

        self.edges[id as usize].ends = [NONE; 2];
        self.vertices[keep as usize].edges.retain(|&e| e != id);
        let discarded = std::mem::take(&mut self.vertices[remove as usize]);
        self.vertices[remove as usize].removed = true;
        let node = &mut self.vertices[keep as usize];
        node.absorb(&discarded, at);
        for e in discarded.edges {
            if e == id {
                continue;
            }
            let side = &mut self.edges[e as usize];
            let slot = usize::from(side.ends[1] == remove);
            side.ends[slot] = keep;
            for f in side.faces {
                if f != NONE {
                    let face = &mut self.faces[f as usize];
                    for v in &mut face.corners {
                        if *v == remove {
                            *v = keep;
                        }
                    }
                }
            }
            if e != duplicates[0].0 && e != duplicates[1].0 {
                node.edges.push(e);
            }
        }

        for (old, new) in duplicates {
            if old == NONE {
                continue;
            }
            let side = self.edges[old as usize];
            let opposite = side.other(keep);
            self.vertices[opposite as usize].edges.retain(|&e| e != old);
            self.edges[old as usize].ends = [NONE; 2];
            self.queue.remove(old);
            if side.count == 1 {
                let f = side.faces[0];
                self.edges[new as usize].attach(f);
                for e in &mut self.faces[f as usize].edges {
                    if *e == old {
                        *e = new;
                    }
                }
            }
        }

        let node = &self.vertices[keep as usize];
        for &e in &node.edges {
            let side = self.edges[e as usize];
            if side.count == 0 {
                self.queue.remove(e);
            } else {
                let other = &self.vertices[side.other(keep) as usize];
                self.queue.set(e, node.cost(other));
            }
        }
        // No other quadrics changed. Reconsider previously rejected edges
        // just outside the contracted vertex's one-ring.
        for &id in &node.edges {
            for f in self.edges[id as usize].faces {
                if f == NONE {
                    continue;
                }
                let face = self.faces[f as usize];
                let k = face.index(keep);
                if face.edges[k] != id {
                    continue;
                }
                let outer = face.edges[(k + 1) % 3];
                if self.queue.deferred(outer) {
                    let [a, b] = self.edges[outer as usize]
                        .ends
                        .map(|v| &self.vertices[v as usize]);
                    self.queue.set(outer, a.cost(b));
                }
            }
        }
    }

    fn finish(mut self, join: bool, return_edges: bool) -> (Surface, Vec<u32>, Vec<[u32; 2]>) {
        let mut vertices = Vec::new();
        let mut indices = vec![NONE; self.vertices.len()];
        for (i, v) in self.vertices.into_iter().enumerate() {
            if !v.removed {
                indices[i] = vertices.len() as u32;
                vertices.push(v.position.to_array());
            }
        }
        let mut polygons: Vec<_> = self
            .faces
            .iter()
            .map(|face| {
                let [a, b, c] = face
                    .corners
                    .map(|v| if v == NONE { NONE } else { indices[v as usize] });
                [a, b, c, NONE]
            })
            .collect();
        if join {
            // Each pair still occupying its original two slots shares
            // the temporary diagonal. The two triangles become one new
            // polygon in the most recently vacated face slot.
            let count = polygons.len() / 2;
            let mut available = self.last_free as usize;
            for i in 0..count {
                let [a, c, d, left] = polygons[i];
                let [_, b, _, right] = polygons[i + count];
                if left != NONE || right != NONE || a == NONE || b == NONE || b == d {
                    continue;
                }
                let quad = [c, d, a, b];
                if !polygons::convex(quad.map(|v| Vec3::from(vertices[v as usize]))) {
                    continue;
                }
                if return_edges {
                    let diagonal = self.faces[i].edges[0];
                    self.edges[diagonal as usize].ends = [NONE; 2];
                }
                if available < polygons.len() {
                    polygons[available] = quad;
                } else {
                    polygons.push(quad);
                }
                polygons[i] = [NONE; 4];
                polygons[i + count] = [NONE; 4];
                available = i + count;
            }
        }
        let edges = if return_edges {
            self.edges
                .into_iter()
                .filter(|edge| edge.ends[0] != NONE)
                .map(|edge| edge.ends.map(|v| indices[v as usize]))
                .collect()
        } else {
            Vec::new()
        };
        let (surface, ids) = surface_from_faces(vertices, polygons);
        (surface, ids, edges)
    }
}

fn surface_from_faces(vertices: Vec<[f32; 3]>, faces: Vec<[u32; 4]>) -> (Surface, Vec<u32>) {
    let mut triangles = Vec::new();
    let mut ids = Vec::new();
    for (i, face) in faces.into_iter().filter(|f| f[0] != NONE).enumerate() {
        if face[3] == NONE {
            triangles.push([face[0], face[1], face[2]]);
            ids.push(i as u32);
        } else {
            triangles.extend(polygons::tessellate(&vertices, face));
            ids.extend([i as u32; 2]);
        }
    }
    (
        Surface {
            vertices,
            triangles,
        },
        ids,
    )
}

// Smooth normals only resolve priorities in flat neighbourhoods. These
// use component-wise division, while facet planes use a rounded reciprocal.
fn direction(v: Vec3) -> Vec3 {
    if v.length_squared() > 1e-35 {
        v / v.length()
    } else {
        Vec3::ZERO
    }
}

fn accumulate_normal<const N: usize>(vertices: &mut [Vertex], corners: [u32; N], n: Vec3) {
    let points = corners.map(|i| vertices[i as usize].position);
    for (i, &v) in corners.iter().enumerate() {
        let a = direction(points[(i + N - 1) % N] - points[i]);
        let b = direction(points[(i + 1) % N] - points[i]);
        vertices[v as usize].normal += n * voxel::corner_angle(a.dot(b));
    }
}
#[cfg(test)]
mod tests;
