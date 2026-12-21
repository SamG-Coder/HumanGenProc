//! Bidirectional normal projection for the preserve-volume option. The
//! triangles and their order are those of the original, unjoined surface.
use super::normals::normals;
use glam::Vec3;

struct Node {
    low: Vec3,
    high: Vec3,
    skip: usize,
    indices: std::ops::Range<usize>,
}

// Flat median tree with a skip index at each branch. This makes a bounded
// line query cheap on the much denser second remesh.
fn build(nodes: &mut Vec<Node>, triangles: &mut [[u32; 3]], positions: &[[f32; 3]], offset: usize) {
    let mut low = Vec3::MAX;
    let mut high = Vec3::MIN;
    for f in triangles.iter() {
        for &id in f {
            let p = Vec3::from(positions[id as usize]);
            low = low.min(p);
            high = high.max(p);
        }
    }
    let index = nodes.len();
    nodes.push(Node {
        low,
        high,
        skip: index + 1,
        indices: offset..offset + triangles.len(),
    });
    if triangles.len() > 8 {
        let size = high - low;
        let axis = size.max_position();
        let center = |f: &[u32; 3]| {
            f.iter()
                .map(|&id| positions[id as usize][axis])
                .sum::<f32>()
        };
        let pivot = triangles.len() / 2;
        triangles.select_nth_unstable_by(pivot, |a, b| center(a).total_cmp(&center(b)));
        let (a, b) = triangles.split_at_mut(pivot);
        build(nodes, a, positions, offset);
        build(nodes, b, positions, offset + pivot);
        nodes[index].indices = 0..0;
        nodes[index].skip = nodes.len();
    }
}

struct Line {
    point: Vec3,
    z: usize,
    x: usize,
    y: usize,
    shear: Vec3,
}

impl Line {
    fn new(point: Vec3, dir: Vec3) -> Self {
        let z = dir.abs().max_position();
        let x = (z + 1) % 3;
        let y = (z + 2) % 3;
        let shear = Vec3::new(dir[x], dir[y], 1.) * dir[z].recip();
        Self {
            point,
            z,
            x,
            y,
            shear,
        }
    }

    // Watertight ray/triangle intersection in dominant-axis coordinates.
    // A signed parameter gives the nearest hit along either normal.
    fn distance(&self, tri: [Vec3; 3]) -> f32 {
        let [a, b, c] = tri.map(|p| {
            let d = p - self.point;
            Vec3::new(
                d[self.x] - d[self.z] * self.shear.x,
                d[self.y] - d[self.z] * self.shear.y,
                d[self.z],
            )
        });
        let area = |p: Vec3, q: Vec3| p.x * q.y - p.y * q.x;
        let weights = Vec3::new(area(c, b), area(a, c), area(b, a));
        if weights.min_element() < 0. && weights.max_element() > 0. {
            return f32::INFINITY;
        }
        let det = weights.x + weights.y + weights.z;
        if det == 0. {
            return f32::INFINITY;
        }
        let height = weights.dot(Vec3::new(a.z, b.z, c.z));
        height * self.shear.z * det.recip()
    }
}

pub(super) fn project(
    points: &mut [[f32; 3]],
    faces: &[[u32; 4]],
    source: &[[f32; 3]],
    triangles: &[[u32; 3]],
    limit: f32,
) {
    let normals = normals(points, faces.iter().map(|q| q.as_slice()));
    let mut triangles = triangles.to_vec();
    let mut nodes = Vec::new();
    build(&mut nodes, &mut triangles, source, 0);
    for (xyz, normal) in points.iter_mut().zip(normals) {
        let p = Vec3::from(*xyz);
        let Some(dir) = normal.try_normalize() else {
            continue;
        };
        let line = Line::new(p, dir);
        let inv = dir.recip();
        let mut distance = f32::INFINITY;
        let mut i = 0;
        while i < nodes.len() {
            let node = &nodes[i];
            let a = (node.low - p) * inv;
            let b = (node.high - p) * inv;
            let range = limit.min(distance.abs());
            if a.min(b).max_element().max(-range) > a.max(b).min_element().min(range) {
                i = node.skip;
                continue;
            }
            for tri in &triangles[node.indices.clone()] {
                let t = line.distance(tri.map(|v| Vec3::from(source[v as usize])));
                if t.abs() < distance.abs() {
                    distance = t;
                }
            }
            i += 1;
        }
        let hit = p + dir * distance;
        if hit.distance_squared(p) <= limit * limit {
            *xyz = hit.to_array();
        }
    }
}
