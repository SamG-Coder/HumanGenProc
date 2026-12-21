//! Signed narrow band around the union of the original shells.
//! Squared distances are evaluated in index space with double precision,
//! rounded to singles for the field and converted back to millimetres.
use super::grid::{AXES, LEAF, Layout, neighborhood};
use glam::{DVec3, Vec3};

const RADIUS_SQ: f32 = 0.75;

struct Triangle {
    a: DVec3,
    b: DVec3,
    c: DVec3,
    ab: DVec3,
    ac: DVec3,
    // Gram matrix of the two edges, reused for every voxel centre.
    ab_sq: f64,
    ab_ac: f64,
    ac_sq: f64,
}
impl Triangle {
    fn new(indices: [u32; 3], points: &[DVec3]) -> Self {
        let [a, c, b] = indices.map(|i| points[i as usize]);
        let ab = b - a;
        let ac = c - a;
        Self {
            a,
            b,
            c,
            ab,
            ac,
            ab_sq: ab.length_squared(),
            ab_ac: ab.dot(ac),
            ac_sq: ac.length_squared(),
        }
    }

    // Closest point in the seven Voronoi regions of a triangle.
    fn closest(&self, p: DVec3) -> DVec3 {
        // Project once relative to A. Subtracting a Gram column gives
        // the projections relative to B or C.
        let ap = p - self.a;
        let (x, y) = (ap.dot(self.ab), ap.dot(self.ac));
        if x <= 0. && y <= 0. {
            return self.a;
        }
        let (u, v) = (x - self.ab_sq, y - self.ab_ac);
        if u >= 0. && v <= u {
            return self.b;
        }
        let wc = x * v - y * u;
        if wc <= 0. && x >= 0. && u <= 0. {
            return self.a + self.ab * (x / (x - u));
        }
        let (s, t) = (x - self.ab_ac, y - self.ac_sq);
        if t >= 0. && s <= t {
            return self.c;
        }
        let wb = s * y - t * x;
        if wb <= 0. && y >= 0. && t <= 0. {
            return self.a + self.ac * (y / (y - t));
        }
        let wa = u * t - v * s;
        if wa <= 0. && v >= u && s >= t {
            return self.b + (self.c - self.b) * ((v - u) / ((v - u) + (s - t)));
        }
        let inv = (wa + wb + wc).recip();
        self.a + self.ab * (wb * inv) + self.ac * (wc * inv)
    }
}

// Starting at the first corner, walk each triangle's intersected cells and
// retain one additional layer of samples for sign recovery and gradients.
fn rasterize(grid: &Layout, points: &[DVec3], faces: &[[u32; 3]]) -> (Vec<f32>, Vec<u32>) {
    let mut dist = vec![f32::INFINITY; grid.len()];
    let mut nearest = vec![u32::MAX; grid.len()];
    let mut visited = vec![u32::MAX; grid.len()];
    let mut stack = Vec::new();
    let neighbors = neighborhood();
    for (id, &face) in faces.iter().enumerate() {
        let tri = Triangle::new(face, points);
        let start = tri.a.floor().as_ivec3();
        stack.push(start);
        while let Some(p) = stack.pop() {
            for &step in &neighbors {
                let q = p + step;
                let k = grid.locate(q);
                if visited[k] == id as u32 {
                    continue;
                }
                visited[k] = id as u32;
                let v = q.as_dvec3();
                let d = v.distance_squared(tri.closest(v)) as f32;
                if d < dist[k] {
                    dist[k] = d;
                    nearest[k] = id as u32;
                }
                if d <= RADIUS_SQ && q != start {
                    stack.push(q);
                }
            }
        }
    }
    (dist, nearest)
}

// Mark the 6-connected exterior with a negative squared distance until
// the distance transform below switches to the usual negative interior.
fn trace(grid: &Layout, dist: &mut [f32]) {
    let links = grid.links();
    let strides = [64, 8, 1];
    let mut queue = std::collections::VecDeque::new();
    let seed = |i: usize, queue: &mut std::collections::VecDeque<usize>, dist: &mut [f32]| {
        if dist[i] > RADIUS_SQ {
            dist[i] = -dist[i];
            queue.push_back(i)
        }
    };
    for (leaf, neighbors) in links.iter().enumerate() {
        for (side, &other) in neighbors.iter().enumerate() {
            if other != usize::MAX {
                continue;
            }
            let axis = side / 2;
            let base = leaf * LEAF + (side % 2) * 7 * strides[axis];
            for u in 0..8 {
                for v in 0..8 {
                    seed(
                        base + u * strides[(axis + 1) % 3] + v * strides[(axis + 2) % 3],
                        &mut queue,
                        dist,
                    );
                }
            }
        }
    }
    while let Some(i) = queue.pop_front() {
        for (axis, &stride) in strides.iter().enumerate() {
            let digit = (i / stride) % 8;
            if digit > 0 {
                seed(i - stride, &mut queue, dist)
            } else {
                let other = links[i / LEAF][axis * 2];
                if other != usize::MAX {
                    seed(other + i % LEAF + 7 * stride, &mut queue, dist)
                }
            }
            if digit < 7 {
                seed(i + stride, &mut queue, dist)
            } else {
                let other = links[i / LEAF][axis * 2 + 1];
                if other != usize::MAX {
                    seed(other + i % LEAF - 7 * stride, &mut queue, dist)
                }
            }
        }
    }
}

// Resolve samples that intersect the boundary using supporting half-spaces
// from unambiguous exterior neighbours. This also masks buried surfaces.
fn classify(
    grid: &Layout,
    dist: &mut [f32],
    nearest: &[u32],
    points: &[DVec3],
    faces: &[[u32; 3]],
) {
    let around = neighborhood();
    // The source validation stencil checks +X in place of the (+X,-Z)
    // diagonal within a leaf. Across a leaf boundary it checks both.
    let sampled = |i: usize, j: usize| {
        j != usize::MAX && !(j == i + 63 && j / LEAF == i / LEAF && !i.is_multiple_of(8))
    };
    for i in 0..dist.len() {
        if !dist[i].is_finite() || dist[i] >= -RADIUS_SQ {
            continue;
        }
        let p = grid.position(i);
        let v = p.as_dvec3();
        let tri = Triangle::new(faces[nearest[i] as usize], points);
        let q = tri.closest(v);
        let dir = v - q;
        for &step in &around {
            let n = p + step;
            let j = grid.locate(n);
            if j != usize::MAX
                && (0.0..=RADIUS_SQ).contains(&dist[j])
                && (n.as_dvec3() - q).dot(dir) > 0.
            {
                dist[j] = -dist[j];
            }
        }
    }
    for i in 0..dist.len() {
        if !(0.0..=RADIUS_SQ).contains(&dist[i]) {
            continue;
        }
        let p = grid.position(i);
        if !around.iter().any(|&step| {
            let j = grid.locate(p + step);
            sampled(i, j) && dist[j] < 0.
        }) {
            dist[i] = RADIUS_SQ + 1e-7
        }
    }
    for i in 0..dist.len() {
        if !dist[i].is_finite() || dist[i] <= RADIUS_SQ {
            continue;
        }
        let p = grid.position(i);
        if !around.iter().any(|&step| {
            let j = grid.locate(p + step);
            sampled(i, j) && dist[j] <= RADIUS_SQ
        }) {
            dist[i] = f32::INFINITY
        }
    }
}

pub(super) fn raw(vertices: &[[f32; 3]], faces: &[[u32; 3]], dx: f32) -> (Layout, Vec<f32>) {
    let points: Vec<_> = vertices
        .iter()
        .map(|&a| (Vec3::from(a) / dx).as_dvec3())
        .collect();
    let grid = Layout::new(&points, faces);
    let (mut dist, nearest) = rasterize(&grid, &points, faces);
    trace(&grid, &mut dist);
    classify(&grid, &mut dist, &nearest, &points, faces);
    for value in &mut dist {
        let sign = if *value < 0. { dx } else { -dx };
        *value = sign * value.abs().sqrt();
    }
    (grid, dist)
}

// One upwind Godunov step on an offset surface removes shallow interior
// creases before the isovalue is extracted. Samples beyond the active band
// retain a constant background of one voxel on their respective side.
pub(super) fn normalize(grid: &Layout, mut field: Vec<f32>, dx: f32) -> Vec<f32> {
    let offset = (0.8 * f64::from(dx)) as f32;
    let mut result = Vec::with_capacity(field.len());
    for d in &mut field {
        if d.is_finite() {
            *d -= offset
        }
    }
    for (i, &d) in field.iter().enumerate() {
        if !d.is_finite() {
            result.push(dx.copysign(d));
            continue;
        }
        let p = grid.position(i);
        let delta = |q| {
            let j = grid.locate(q);
            let value = if j == usize::MAX {
                dx.copysign(d)
            } else {
                field[j]
            };
            let value = if value.is_finite() {
                value
            } else {
                dx.copysign(value)
            };
            if d > 0. { d - value } else { value - d }
        };
        let mut grad_sq = 0.;
        for axis in AXES {
            let diff = delta(p - axis).max(delta(p + axis)).max(0.);
            grad_sq += diff * diff;
        }
        let speed = d / (d * d + grad_sq).sqrt();
        let next = d - dx * speed * (grad_sq.sqrt() * dx.recip() - 1.);
        result.push((d.min(next) + (offset - 1e-7)).clamp(-dx, dx));
    }
    result
}
