//! Recover the unclosed eyelid rims and the forward-facing brow surface
//! directly from the supplied skin. No vertex IDs are prescribed.
use glam::DVec3;
use human_assembly::Mesh;
use std::collections::BTreeMap;

type Triangle = [u32; 3];

pub(super) struct Anchor {
    pub ids: Triangle,
    pub weights: DVec3,
}

impl Anchor {
    pub fn blend(&self, points: &[DVec3]) -> DVec3 {
        let [a, b, c] = self.ids.map(|id| points[id as usize]);
        a * self.weights.x + b * self.weights.y + c * self.weights.z
    }
}

pub(super) struct Face {
    pub vertices: Vec<DVec3>,
    pub normals: Vec<DVec3>,
    projected: BTreeMap<[i32; 2], Vec<Triangle>>,
    rim: BTreeMap<u32, Vec<u32>>,
    margin: Vec<Triangle>,
}

fn cell(x: f64, z: f64) -> [i32; 2] {
    [(x / 4.).floor() as i32, (z / 4.).floor() as i32]
}

impl Face {
    pub fn new(mesh: &Mesh) -> Result<Self, String> {
        if mesh.vertices.is_empty() || !mesh.vertices.iter().flatten().all(|v| v.abs() < 5.) {
            return Err("Invalid host skin positions".into());
        }
        let vertices: Vec<_> = mesh
            .vertices
            .iter()
            .map(|&[x, y, z]| DVec3::from([x * 1000., -z * 1000., y * 1000.].map(f64::from)))
            .collect();
        let mut projected = BTreeMap::<_, Vec<Triangle>>::new();
        let mut forehead = vec![false; vertices.len()];
        let mut edges = Vec::new();
        for &ids in &mesh.triangles {
            if ids.iter().any(|&i| i as usize >= vertices.len()) {
                return Err("Invalid face triangle".into());
            }
            let [a, b, c] = ids.map(|id| vertices[id as usize]);
            if a.z.max(b.z).max(c.z) <= 1500. {
                continue;
            }
            // Edges used by one triangle are true surface boundaries.
            for [i, j] in [[0, 1], [1, 2], [2, 0]] {
                if [i, j].iter().all(|&k| vertices[ids[k] as usize].z > 1500.) {
                    edges.push([ids[i].min(ids[j]), ids[i].max(ids[j])]);
                }
            }
            let center = (a + b + c) / 3.;
            if center.y >= -58.
                || center.z <= 1595.
                || center.z >= 1650.
                || center.x.abs() >= 74.
                || (b - a).cross(c - a).normalize_or_zero().y >= -0.08
            {
                continue;
            }
            for id in ids {
                forehead[id as usize] = true;
            }
            // Index triangle footprints for repeated frontal casts, including
            // a small pad for the original barycentric edge tolerance.
            let lo = a.min(b).min(c);
            let hi = a.max(b).max(c);
            let [x0, z0] = cell(lo.x - 0.001, lo.z - 0.001);
            let [x1, z1] = cell(hi.x + 0.001, hi.z + 0.001);
            for x in x0..=x1 {
                for z in z0..=z1 {
                    projected.entry([x, z]).or_default().push(ids);
                }
            }
        }
        edges.sort_unstable();
        let mut rim = BTreeMap::<u32, Vec<u32>>::new();
        for group in edges.chunk_by(|a, b| a == b) {
            if let &[[i, j]] = group {
                rim.entry(i).or_default().push(j);
                rim.entry(j).or_default().push(i);
            }
        }
        if projected.is_empty() || rim.is_empty() {
            return Err("Missing brow surface or eyelid rims".into());
        }
        // Include every face incident on a brow vertex in its original order,
        // even if the face itself could not be hit by the frontal projection.
        let mut boundary = vec![false; vertices.len()];
        for &id in rim.keys() {
            boundary[id as usize] = true;
        }
        let mut margin = Vec::new();
        let mut neighbors = Vec::new();
        for &tri in &mesh.triangles {
            if tri.iter().any(|&id| boundary[id as usize]) {
                margin.push(tri);
            }
            if tri.iter().any(|&id| forehead[id as usize]) {
                neighbors.push(tri);
            }
        }
        let normals = crate::hair::normals(&vertices, &neighbors)?;
        Ok(Self {
            vertices,
            normals,
            projected,
            rim,
            margin,
        })
    }

    pub fn cast(&self, x: f64, z: f64) -> Result<Anchor, String> {
        let mut nearest = f64::INFINITY;
        let mut result = None;
        for &ids in self.projected.get(&cell(x, z)).into_iter().flatten() {
            let [a, b, c] = ids.map(|id| self.vertices[id as usize]);
            let (u, v) = (b - a, c - a);
            let det = u.x * v.z - v.x * u.z;
            let s = ((x - a.x) * v.z - (z - a.z) * v.x) / det;
            let t = ((z - a.z) * u.x - (x - a.x) * u.z) / det;
            let weights = DVec3::new(1. - (s + t), s, t);
            if weights.min_element() < -1e-5 {
                continue;
            }
            let y = a.y * weights.x + b.y * s + c.y * t;
            if y < nearest {
                nearest = y;
                result = Some(Anchor { ids, weights });
            }
        }
        result.ok_or_else(|| format!("No brow projection at ({x:.3}, {z:.3}) mm"))
    }

    pub fn lids(&self, sign: f64) -> Result<[Lid; 2], String> {
        let v = |i: u32| self.vertices[i as usize];
        let mut ids: Vec<_> = self
            .rim
            .keys()
            .copied()
            .filter(|&i| sign * v(i).x > 0.)
            .collect();
        if ids.len() != 42 || ids.iter().any(|id| self.rim[id].len() != 2) {
            return Err("Expected a closed 42-edge eyelid rim".into());
        }
        ids.sort_by(|&i, &j| v(i).x.abs().total_cmp(&v(j).x.abs()));
        let (start, end) = (ids[0], ids[ids.len() - 1]);
        let arc = |first: u32| -> Result<_, String> {
            let mut path = vec![start, first];
            let (mut last, mut current) = (start, first);
            while current != end {
                let next = self
                    .rim
                    .get(&current)
                    .and_then(|adj| adj.iter().find(|&&i| i != last))
                    .copied()
                    .ok_or("Broken eyelid rim")?;
                if path.contains(&next) || sign * v(next).x <= 0. {
                    return Err("Disconnected eyelid rim".into());
                }
                path.push(next);
                (last, current) = (current, next);
            }
            Ok(path)
        };
        let [a, b] = [self.rim[&start][0], self.rim[&start][1]];
        let mut paths = [arc(a)?, arc(b)?];
        if paths[0].len() + paths[1].len() != ids.len() + 2 {
            return Err("Incomplete eyelid arcs".into());
        }
        let height = |path: &[u32]| path.iter().map(|&i| v(i).z).sum::<f64>() / path.len() as f64;
        paths.sort_by(|a, b| height(a).total_cmp(&height(b)));
        Ok([Lid::new(self, &paths[0])?, Lid::new(self, &paths[1])?])
    }
}

struct Segment {
    start: DVec3,
    end: DVec3,
    from: f64,
    to: f64,
    triangles: [Triangle; 2],
}

pub(super) struct Lid {
    segments: Vec<Segment>,
    length: f64,
    inner: f64,
}

impl Lid {
    fn new(face: &Face, path: &[u32]) -> Result<Self, String> {
        let v = |i: u32| face.vertices[i as usize];
        let front = |&id: &u32| {
            let target = v(id) - DVec3::Y * 2.;
            face.margin
                .iter()
                .flatten()
                .copied()
                .find(|&i| (v(i) - target).abs().max_element() < 0.01)
                .ok_or("Missing anterior eyelid margin")
        };
        let outer = path.iter().map(front).collect::<Result<Vec<_>, _>>()?;
        let mut segments = Vec::new();
        let mut length = 0.;
        for i in 1..path.len() {
            let quad = [path[i - 1], path[i], outer[i - 1], outer[i]];
            let triangles = face
                .margin
                .iter()
                .copied()
                .filter(|tri| tri.iter().all(|id| quad.contains(id)))
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| "Invalid eyelid margin quad")?;
            let (start, end) = (v(outer[i - 1]), v(outer[i]));
            let next = length + start.distance(end);
            segments.push(Segment {
                start,
                end,
                from: length,
                to: next,
                triangles,
            });
            length = next;
        }
        if length <= 3.5 {
            return Err("Eyelid margin too short".into());
        }
        Ok(Self {
            segments,
            length,
            inner: v(path[0]).x.abs(),
        })
    }

    pub fn inner_x(&self) -> f64 {
        self.inner
    }

    pub fn anchor(&self, face: &Face, s: f64, depth: f64) -> Result<Anchor, String> {
        // Leave 3 mm at the tear duct and 0.5 mm at the outer corner.
        let along = 3. + (self.length - 3.5) * s;
        let seg = self
            .segments
            .iter()
            .find(|seg| seg.to >= along)
            .ok_or("Invalid eyelid distance")?;
        let t = (along - seg.from) / (seg.to - seg.from);
        let root = seg.start * (1. - t) + seg.end * t + DVec3::Y * (2. * depth);
        for ids in seg.triangles {
            let [a, b, c] = ids.map(|id| face.vertices[id as usize]);
            // Least-squares barycentric coordinates in the three-dimensional quad.
            let (u, v, d) = (b - a, c - a, root - a);
            let (uu, uv, vv) = (u.dot(u), u.dot(v), v.dot(v));
            let det = uu * vv - uv * uv;
            if det <= 0. {
                continue;
            }
            let (du, dv) = (d.dot(u), d.dot(v));
            let s = (du * vv - dv * uv) / det;
            let t = (dv * uu - du * uv) / det;
            let weights = DVec3::new(1. - (s + t), s, t);
            if weights.min_element() > -1e-4 {
                return Ok(Anchor { ids, weights });
            }
        }
        Err("Unattached eyelash".into())
    }
}
