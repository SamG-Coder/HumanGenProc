use glam::{DVec3, Vec2, Vec3};
use human_assembly::Mesh;

pub(super) fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Same corner-angle approximation as the smooth mesh renderer.
fn angle(dot: f32) -> f32 {
    let t = (1. - dot.abs()).max(0.);
    let x = 1. - t;
    let p =
        ((-0.021_640_95 * x + 0.077_980_48) * x - 0.213_300_99) * x + std::f32::consts::FRAC_PI_2;
    let a = t.sqrt() * p;
    if dot < 0. {
        std::f32::consts::PI - a
    } else {
        a
    }
}

/// Angle-weighted Blender-space normals for the triangular skin in mm.
pub(crate) fn normals(vertices: &[DVec3], triangles: &[[u32; 3]]) -> Result<Vec<DVec3>, String> {
    if vertices.is_empty()
        || triangles.is_empty()
        || vertices
            .iter()
            .any(|v| !v.is_finite() || v.abs().max_element() > 5000.)
    {
        return Err("Invalid skin positions for guide attachment".into());
    }
    let mut sums = vec![Vec3::ZERO; vertices.len()];
    for face in triangles {
        let ids = face.map(|id| id as usize);
        if ids.iter().any(|&i| i >= vertices.len()) {
            return Err("Guide skin triangle outside surface".into());
        }
        let points = ids.map(|i| vertices[i].as_vec3());
        let mut previous = points[2];
        let mut newell = Vec3::ZERO;
        let mut edges = [Vec3::ZERO; 3];
        for (j, p) in points.into_iter().enumerate() {
            let d = previous - p;
            let q = previous + p;
            newell += d * Vec3::new(q.y, q.z, q.x);
            edges[j] = d.normalize_or_zero();
            previous = p;
        }
        let n = Vec3::new(newell.y, newell.z, newell.x)
            .try_normalize()
            .unwrap_or(Vec3::Z);
        for j in 0..3 {
            sums[ids[j]] += n * angle(-edges[j].dot(edges[(j + 1) % 3]));
        }
    }
    Ok(sums
        .into_iter()
        .map(|n| n.normalize_or_zero().as_dvec3())
        .collect())
}

// Original region ramps and 24 passes of directed one-ring diffusion. Across
// the armpit an arm and torso can be close in space but far along the mesh.
fn limbs(vertices: &[DVec3], triangles: &[[u32; 3]]) -> Vec<Vec2> {
    let mut field: Vec<_> = vertices
        .iter()
        .map(|v| {
            let arm = smooth((v.x.abs() - 155.) / 47.)
                * smooth((v.z - 510.) / 130.)
                * smooth((1480. - v.z) / 160.);
            Vec2::new(
                arm as f32,
                ((1. - arm) * smooth((938. - v.z) / 182.)) as f32,
            )
        })
        .collect();
    let mut weights = vec![0f32; vertices.len()];
    for &i in triangles.as_flattened() {
        weights[i as usize] += 1.;
    }
    for w in &mut weights {
        *w = 0.48 / w.max(1.);
    }
    let mut neighbors = vec![Vec2::ZERO; vertices.len()];
    for _ in 0..24 {
        neighbors.fill(Vec2::ZERO);
        for face in triangles {
            let [a, b, c] = face.map(|id| id as usize);
            neighbors[a] += field[c];
            neighbors[b] += field[a];
            neighbors[c] += field[b];
        }
        for ((q, n), w) in field.iter_mut().zip(&neighbors).zip(&weights) {
            *q = *q * 0.52 + *n * *w;
        }
    }
    field
}

// The original atlas diffused through skin that was later clipped near
// the wrist. Fit a cubic boundary in the local YZ plane to continue the
// 40% arm contour at that cut. Only this narrow band needs the extension.
fn wrist(p: DVec3) -> bool {
    if !(685.0..900.).contains(&p.z) || p.x.abs() >= 187. {
        return true;
    }
    let y = (p.y - 20.) / 30.;
    let z = (p.z - 830.) / 70.;
    let offset = -0.24683
        + z * (-0.07261 + z * (0.5502 + 0.57922 * z))
        + y * (0.32405 + z * (0.62997 - 0.36701 * z) + y * (0.37324 - 0.67990 * z - 0.94496 * y));
    p.x.abs() + offset >= 176.
}

pub(super) struct Face {
    pub ids: [u32; 3],
    pub centre: DVec3,
    pub normal: DVec3,
    pub area: f64,
    pub arm: bool,
    pub leg: bool,
}

pub(super) struct Skin {
    pub vertices: Vec<DVec3>,
    pub normals: Vec<DVec3>,
    pub faces: Vec<Face>,
}

impl Skin {
    pub fn new(mesh: &Mesh) -> Result<Self, String> {
        let vertices: Vec<_> = mesh
            .vertices
            .iter()
            .map(|&[x, y, z]| (Vec3::new(x, -z, y) * 1000.).as_dvec3())
            .collect();
        let triangles = &mesh.triangles;
        let normals = normals(&vertices, triangles)?;
        let weights = limbs(&vertices, triangles);
        let mut faces = Vec::with_capacity(triangles.len());
        for &ids in triangles {
            let [a, b, c] = ids.map(|id| vertices[id as usize]);
            let d = (b - a).cross(c - a);
            let area = d.length() * 0.5;
            if area <= 0.0001 {
                continue;
            }
            let centre = (a + b + c) / 3.;
            let [i, j, k] = ids.map(|id| id as usize);
            let w = (weights[i] + weights[j] + weights[k]) / 3.;
            // The coarse opaque guard has no atlas attributes. Its two
            // upper triangles still participate in the original torso mask.
            let guard = area > 1000.;
            let arm = !guard && w.x > 0.40 && wrist(centre);
            let leg = !guard && w.y > 0.45;
            faces.push(Face {
                ids,
                centre,
                normal: d / (2. * area),
                area,
                arm,
                leg,
            });
        }
        Ok(Self {
            vertices,
            normals,
            faces,
        })
    }
}
