//! Bulbar conjunctiva from the open scleral rim and its radial support.
//! Follow the construction in PSN511-registration/corners.py in the eye's
//! rest frame. Only the inputs and output use canonical assembly metres.
use crate::Surface;
use glam::DVec3;
use human_assembly::Mesh;
use std::f64::consts::FRAC_PI_2;

const RIM: usize = 32;
const SUBDIVISIONS: usize = 8;
const WIDTH: usize = RIM * SUBDIVISIONS;
const BANDS: usize = 48;
const COUNT: usize = WIDTH * (BANDS + 1);

/// Sclera-only construction. Estimate the lateral and vertical centre from
/// the rim and use the 23.8 mm axial length from the eye registration.
/// This path has no information about tendon insertions.
pub fn generate(sclera: &Mesh) -> Result<Surface, String> {
    let globe = Globe::new(sclera)?;
    let mut centre = globe.rim.iter().map(|&i| globe.points[i]).sum::<DVec3>() / RIM as f64;
    centre.y = globe.rear() - 23.8 / 2.;
    globe.drape(centre, &[])
}

/// Rebuild the registered globe pivot and drape over the four rectus
/// muscles in any order. Supply native rest surfaces for the same eye.
pub fn generate_with_support(
    sclera: &Mesh,
    iris: &Mesh,
    cornea: &Mesh,
    rectus: [&Mesh; 4],
) -> Result<Surface, String> {
    let globe = Globe::new(sclera)?;
    let iris = millimetres(iris)?;
    let cornea = millimetres(cornea)?;
    let lo = iris.iter().copied().fold(DVec3::INFINITY, DVec3::min);
    let hi = iris.iter().copied().fold(DVec3::NEG_INFINITY, DVec3::max);
    let front = cornea.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let mut centre = (lo + hi) * 0.5;
    centre.y = (front + globe.rear()) * 0.5;
    // The source pivot is a single-precision scene transform.
    globe.drape(centre.as_vec3().as_dvec3(), &rectus)
}

fn millimetres(mesh: &Mesh) -> Result<Vec<DVec3>, String> {
    if mesh.vertices.is_empty()
        || mesh
            .vertices
            .iter()
            .flatten()
            .any(|x| !(x * 1000.).is_finite())
    {
        return Err("Empty or non-finite eye surface".into());
    }
    Ok(mesh
        .vertices
        .iter()
        .map(|&[x, y, z]| DVec3::from([x, -z, y].map(|a| f64::from(a * 1000.))))
        .collect())
}

fn triangles(points: &[DVec3], mesh: &Mesh) -> Result<Vec<[usize; 3]>, String> {
    if mesh.triangles.is_empty() {
        return Err("Empty eye support".into());
    }
    mesh.triangles
        .iter()
        .map(|ids| {
            let [a, b, c] = ids.map(|i| i as usize);
            if a.max(b).max(c) >= points.len() || a == b || b == c || c == a {
                return Err("Invalid eye support triangle".into());
            }
            Ok([a, b, c])
        })
        .collect()
}

fn median(mut values: Vec<f64>) -> f64 {
    let n = values.len();
    let (left, mid, _) = values.select_nth_unstable_by(n / 2, f64::total_cmp);
    if n.is_multiple_of(2) {
        (left.iter().copied().fold(f64::NEG_INFINITY, f64::max) + *mid) * 0.5
    } else {
        *mid
    }
}

struct Globe {
    points: Vec<DVec3>,
    faces: Vec<[usize; 3]>,
    rim: Vec<usize>,
    boundary: Vec<(usize, usize)>,
    step: f64,
}

impl Globe {
    fn new(sclera: &Mesh) -> Result<Self, String> {
        let points = millimetres(sclera)?;
        let faces = triangles(&points, sclera)?;
        let mut edges = Vec::with_capacity(faces.len() * 3);
        for &[a, b, c] in &faces {
            for (i, j) in [(a, b), (b, c), (c, a)] {
                edges.push((i.min(j), i.max(j)));
            }
        }
        edges.sort_unstable();
        let mut lengths = Vec::new();
        let mut rim = Vec::new();
        let mut boundary = Vec::new();
        for group in edges.chunk_by(|a, b| a == b) {
            let (i, j) = group[0];
            match group.len() {
                1 => {
                    rim.extend([i, j]);
                    boundary.push((i, j));
                }
                2 => {}
                _ => return Err("Non-manifold sclera".into()),
            }
            lengths.push(points[i].distance(points[j]));
        }
        rim.sort_unstable();
        if rim.len() != RIM * 2 || rim.chunk_by(|a, b| a == b).any(|g| g.len() != 2) {
            return Err("Expected a 32-edge limbus".into());
        }
        rim.dedup();
        Ok(Self {
            points,
            faces,
            rim,
            boundary,
            step: median(lengths),
        })
    }

    fn rear(&self) -> f64 {
        self.points
            .iter()
            .map(|p| p.y)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    fn drape(mut self, centre: DVec3, rectus: &[&Mesh]) -> Result<Surface, String> {
        for p in &mut self.points {
            *p -= centre;
        }
        let radius = median(self.points.iter().map(|p| p.length()).collect());
        if !(self.step > 0. && self.step < 2. * radius && radius < 25.) {
            return Err("Invalid scleral scale or pivot".into());
        }
        // Sagitta of a median native edge. It is a numerical separation,
        // independent of the physical thickness of any tissue.
        let clearance = radius - (radius * radius - self.step * self.step * 0.25).sqrt();
        let angle = |i: usize| self.points[i].z.atan2(self.points[i].x);
        self.rim.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
        for i in 0..RIM {
            let a = self.rim[i];
            let b = self.rim[(i + 1) % RIM];
            if !self.boundary.contains(&(a.min(b), a.max(b))) {
                return Err("Sclera requires a single angular rim".into());
            }
        }
        let mut targets = Vec::new();
        append_faces(&mut targets, &self.points, &self.faces);
        let sclera_end = targets.len();
        for mesh in rectus {
            let mut points = millimetres(mesh)?;
            for p in &mut points {
                *p -= centre;
            }
            append_faces(&mut targets, &points, &triangles(&points, mesh)?);
        }

        let mut directions = vec![DVec3::ZERO; COUNT];
        let mut envelope = vec![0.; COUNT];
        let mut slices = Vec::new();
        for i in 0..WIDTH {
            let edge = i / SUBDIVISIONS;
            let a = self.points[self.rim[edge]];
            let b = self.points[self.rim[(edge + 1) % RIM]];
            let start = a + (b - a) * ((i % SUBDIVISIONS) as f64 / SUBDIVISIONS as f64);
            let radial = DVec3::new(start.x, 0., start.z)
                .try_normalize()
                .ok_or("Degenerate limbus")?;
            let polar = (-start.y / start.length()).acos();
            if !(0.0..FRAC_PI_2).contains(&polar) {
                return Err("Limbus is behind the globe centre".into());
            }
            // All rays in a column share a plane, so reject faces once.
            slices.clear();
            intersecting(&mut slices, &targets[..sclera_end], radial);
            let split = slices.len();
            intersecting(&mut slices, &targets[sclera_end..], radial);
            for j in 0..=BANDS {
                let theta = polar + (FRAC_PI_2 - polar) * j as f64 / BANDS as f64;
                let (sin, cos) = theta.sin_cos();
                let direction = radial * sin - DVec3::Y * cos;
                // Keep the rim as the initial row. A fold of the sclera may
                // cover it on the drape pass, which starts at twice the radius.
                let (base, supports) = if j == 0 {
                    (start.length(), slices.as_slice())
                } else {
                    let hit = outermost(&slices[..split], direction, 1., 25.)
                        .ok_or_else(|| format!("Missing sclera at row {j}, column {i}"))?;
                    (hit, &slices[split..])
                };
                directions[j * WIDTH + i] = direction;
                envelope[j * WIDTH + i] =
                    outermost(supports, direction, base, 2. * base).unwrap_or(base);
            }
        }
        let smooth = blur(&envelope);
        let mut vertices = Vec::with_capacity(COUNT);
        for i in 0..COUNT {
            let p = directions[i] * (envelope[i].max(smooth[i]) + clearance);
            directions[i] = p;
            let [x, y, z] = (p + centre).as_vec3().to_array();
            vertices.push([x, z, -y].map(|v| (f64::from(v) / 1000.) as f32));
        }
        Ok(Surface {
            vertices,
            triangles: tessellate(&directions),
        })
    }
}

type Triangle = [DVec3; 3];

fn append_faces(out: &mut Vec<Triangle>, points: &[DVec3], faces: &[[usize; 3]]) {
    out.extend(
        faces
            .iter()
            .map(|f| f.map(|i| points[i]))
            .filter(|f| f.iter().any(|p| p.y <= 0.)),
    );
}

// Edge planes through the ray origin give unnormalized barycentric weights.
// The intersection distance then takes one division for a successful hit.
struct Slice {
    edges: Triangle,
    volume: f64,
}

fn intersecting(out: &mut Vec<Slice>, faces: &[Triangle], radial: DVec3) {
    let plane = radial.cross(DVec3::Y);
    for &[a, b, c] in faces {
        let [i, j, k] = [a, b, c].map(|p| p.dot(plane));
        if (i > 1e-10 && j > 1e-10 && k > 1e-10)
            || (i < -1e-10 && j < -1e-10 && k < -1e-10)
            || (a.dot(radial) <= 0. && b.dot(radial) <= 0. && c.dot(radial) <= 0.)
        {
            continue;
        }
        let edges = [b.cross(c), c.cross(a), a.cross(b)];
        let volume = a.dot(edges[0]);
        if volume.abs() > 1e-14 {
            // Orient all edge planes inward once, independent of face winding.
            out.push(Slice {
                edges: edges.map(|axis| axis * volume.signum()),
                volume: volume.abs(),
            });
        }
    }
}

fn outermost(slices: &[Slice], ray: DVec3, near: f64, far: f64) -> Option<f64> {
    let mut best = None;
    for slice in slices {
        let [a, b, c] = slice.edges.map(|n| n.dot(ray));
        if a < -1e-10 || b < -1e-10 || c < -1e-10 {
            continue;
        }
        let t = slice.volume / (a + b + c);
        if t >= best.unwrap_or(near) && t <= far {
            best = Some(t);
        }
    }
    best
}

fn blur(values: &[f64]) -> Vec<f64> {
    let mut current = values.to_vec();
    let mut next = vec![0.; COUNT];
    // The original blur includes the centre sample and the *quad* edges.
    // Only the azimuth wraps. The first and last rings have three neighbours.
    for _ in 0..8 {
        for j in 0..=BANDS {
            let offset = j * WIDTH;
            for i in 0..WIDTH {
                let k = offset + i;
                let mut sum = current[k]
                    + current[offset + (i + WIDTH - 1) % WIDTH]
                    + current[offset + (i + 1) % WIDTH];
                if j > 0 {
                    sum += current[k - WIDTH];
                }
                if j < BANDS {
                    sum += current[k + WIDTH];
                }
                next[k] = sum / if j == 0 || j == BANDS { 4. } else { 5. };
            }
        }
        std::mem::swap(&mut current, &mut next);
    }
    current
}

fn tessellate(points: &[DVec3]) -> Vec<[u32; 3]> {
    let mut triangles = Vec::with_capacity(BANDS * WIDTH * 2);
    for j in 0..BANDS {
        for i in 0..WIDTH {
            let a = j * WIDTH + i;
            let d = j * WIDTH + (i + 1) % WIDTH;
            let ids = [a, a + WIDTH, d + WIDTH, d];
            let [p, q, r, s] = ids.map(|id| points[id]);
            let [a, b, c, d] = ids.map(|id| id as u32);
            // Keep the default diagonal unless its triangle normals disagree.
            if (q - p).cross(r - p).dot((r - p).cross(s - p)) < 0. {
                triangles.extend([[a, b, d], [b, c, d]]);
            } else {
                triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
    }
    triangles
}

#[cfg(test)]
mod tests;
