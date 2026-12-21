//! First intersections from a point inside the vault. The bins index
//! directions only. Distances use the original skull triangles.
use glam::DVec3;
use human_assembly::Mesh;

const N: usize = 96;
fn cell(d: DVec3) -> [usize; 3] {
    d.to_array()
        .map(|a| (((a + 1.) * 0.5 * N as f64) as usize).min(N - 1))
}
fn index([x, y, z]: [usize; 3]) -> usize {
    (z * N + y) * N + x
}

pub(super) struct Vault<'a> {
    points: Vec<DVec3>,
    triangles: &'a [[u32; 3]],
    bins: Vec<Vec<u32>>,
}

impl<'a> Vault<'a> {
    pub(super) fn new(mesh: &'a Mesh, origin: DVec3) -> Result<Self, String> {
        let points: Vec<_> = mesh
            .vertices
            .iter()
            .map(|&p| DVec3::from(p.map(f64::from)) - origin)
            .collect();
        if points
            .iter()
            .any(|p| !p.is_finite() || p.length_squared() < 1e-10)
            || mesh.triangles.is_empty()
        {
            return Err("Invalid vault surface".into());
        }
        let directions: Vec<_> = points.iter().map(|p| p.normalize()).collect();
        let mut bins = vec![Vec::new(); N * N * N];
        for (id, &triangle) in mesh.triangles.iter().enumerate() {
            if triangle.iter().any(|&i| i as usize >= points.len()) {
                return Err("Invalid vault triangle".into());
            }
            let [a, b, c] = triangle.map(|i| directions[i as usize]);
            // A projected ray is a normalized convex combination of the
            // three unit directions. Its unnormalized length lies between
            // their smallest projection onto a and one.
            let bound = a.dot(b).min(a.dot(c));
            if bound < 0.5 {
                return Err("Vault triangle subtends an excessive angle".into());
            }
            let lo = a.min(b).min(c);
            let hi = a.max(b).max(c);
            let [x0, y0, z0] = cell(lo.min(lo / bound));
            let [x1, y1, z1] = cell(hi.max(hi / bound));
            for z in z0..=z1 {
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        bins[index([x, y, z])].push(id as u32);
                    }
                }
            }
        }
        Ok(Self {
            points,
            triangles: &mesh.triangles,
            bins,
        })
    }
    pub(super) fn distance(&self, ray: DVec3) -> f64 {
        let mut distance = f64::INFINITY;
        for &id in &self.bins[index(cell(ray))] {
            let [a, b, c] = self.triangles[id as usize].map(|i| self.points[i as usize]);
            let e = b - a;
            let f = c - a;
            let h = ray.cross(f);
            let det = e.dot(h);
            if det.abs() < 1e-18 {
                continue;
            }
            let u = (-a).dot(h) / det;
            if !(-1e-9..=1.000000001).contains(&u) {
                continue;
            }
            let q = (-a).cross(e);
            let v = ray.dot(q) / det;
            if v < -1e-9 || u + v > 1.000000001 {
                continue;
            }
            let t = f.dot(q) / det;
            if t > 0. {
                distance = distance.min(t)
            }
        }
        distance
    }
}
