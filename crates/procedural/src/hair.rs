//! Deterministic skin-rooted body and facial guides. The original seed,
//! regional controls and flow rules generate both the active and dormant
//! banks. No captured attachments or per-strand data are required.
mod regions;
mod surface;
#[cfg(test)]
mod tests;

use crate::sampling::Rng;
use glam::{DVec3, Vec3};
use human_assembly::{Hair, Mesh};
use regions::{REGIONS, Region};
use surface::Skin;

pub(crate) use surface::normals;

/// Rest body regions in source order. The three optional beard regions
/// occupy empty banks until enabled. Brows and lashes are generated separately.
pub fn generate(skin: &Mesh) -> Result<Vec<Hair>, String> {
    let skin = Skin::new(skin)?;
    REGIONS
        .iter()
        .map(|region| {
            if region.beard() {
                Ok(empty(region, 0))
            } else {
                bank(&skin, region)
            }
        })
        .collect()
}

/// Generate the three optional banks at 100% amount and their original
/// coarse settings. Their anchors refer to the supplied T09 surface.
pub fn beard(skin: &Mesh) -> Result<Vec<Hair>, String> {
    let skin = Skin::new(skin)?;
    REGIONS
        .iter()
        .filter(|region| region.beard())
        .map(|region| bank(&skin, region))
        .collect()
}

/// The source material's melanin control. Hair stores geometry only.
pub fn melanin(name: &str) -> Option<f32> {
    REGIONS
        .iter()
        .find(|region| region.name == name)
        .map(|region| region.pigment)
}

const POINTS: usize = 7;

fn empty(region: &Region, n: usize) -> Hair {
    Hair {
        name: region.name.into(),
        points: POINTS,
        positions: Vec::with_capacity(n * POINTS),
        radii: Vec::with_capacity(n * POINTS),
        anchors: Vec::with_capacity(n),
        weights: Vec::with_capacity(n),
    }
}

// Preserve triangle order. A changed skin may receive a different Poisson
// total. In that case sample evenly spaced ranks from that ordered population
// to preserve the original guide budget, with independent roots per rank.
fn scatter<'a>(skin: &'a Skin, region: &Region) -> Result<Vec<&'a surface::Face>, String> {
    let mut rng = Rng::body();
    rng.advance(region.scatter);
    let mut faces = Vec::new();
    let mut total = 0u64;
    for face in &skin.faces {
        let rate = region.intensity(face);
        if rate <= 0. {
            continue;
        }
        let count = rng.poisson(rate);
        if count > 0 {
            total += count as u64;
            faces.push((face, total));
        }
    }
    if total == 0 {
        return Err(format!("Missing skin for {} guides", region.name));
    }
    let mut i = 0;
    Ok((0..region.pool)
        .map(|j| {
            let rank = (2 * j + 1) as u64 * total / (2 * region.pool) as u64;
            while faces[i].1 <= rank {
                i += 1;
            }
            faces[i].0
        })
        .collect())
}

// Draw whole fields in strand_gen's order, including the hidden candidates.
// This keeps the pattern stable when rank thinning selects fewer strands.
struct Variations {
    bary: Vec<f64>,
    phase: Vec<f64>,
    length: Vec<f64>,
    bend: Vec<f64>,
    twist: Vec<f64>,
    lift: Vec<f64>,
    diameter: Vec<f64>,
    rank: Vec<f64>,
    strength: Vec<f64>,
}
impl Variations {
    fn new(region: &Region) -> Self {
        let n = region.pool;
        let mut rng = Rng::body();
        rng.advance(region.guides);
        Self {
            bary: rng.exponentials(3 * n),
            phase: rng.normals(n),
            length: rng.normals(n),
            bend: rng.normals(n),
            twist: rng.randoms(n),
            lift: rng.normals(n),
            diameter: rng.normals(n),
            rank: rng.randoms(n),
            strength: rng.randoms(n),
        }
    }
}

fn maturity(root: DVec3, strength: f64) -> f32 {
    let patch = root.dot(DVec3::new(0.044, 0.058, 0.081)).sin()
        * root.dot(DVec3::new(0.013, 0.024, 0.032)).sin()
        + 0.55 * root.dot(DVec3::new(0.16, 0.08, -0.04)).sin();
    (strength + patch * 0.36 * strength * (1. - strength)).clamp(1e-5, 1.) as f32 * 100.
}

fn unit(v: DVec3) -> DVec3 {
    v / v.length().max(1e-9)
}

fn bank(skin: &Skin, region: &Region) -> Result<Hair, String> {
    let faces = scatter(skin, region)?;
    let vars = Variations::new(region);
    let amount = if region.beard() { 100. } else { 74. };
    let mut hair = empty(region, region.pool);
    let taper: [f64; POINTS] = std::array::from_fn(|j| {
        let t = j as f64 / 6.;
        0.035 + 0.965 * (1. - t.powf(2.25)).powf(0.82)
    });
    for (i, face) in faces.into_iter().enumerate() {
        if vars.rank[i] as f32 * 100. > amount {
            continue;
        }
        let b = DVec3::from_slice(&vars.bary[3 * i..]);
        let weights = b / (b.x + b.y + b.z);
        let tri = face.ids.map(|id| skin.vertices[id as usize]);
        let [a, b, c] = tri;
        let root = a * weights.x + b * weights.y + c * weights.z;
        let [na, nb, nc] = face.ids.map(|id| skin.normals[id as usize]);
        let normal = unit(na * weights.x + nb * weights.y + nc * weights.z);
        let flow = region.flow(face);
        let tangent = unit(flow - normal * flow.dot(normal));
        let phase = vars.phase[i] * 0.29 + 0.31 * (root.x * 0.064 + root.z * 0.089).sin();
        let direction = unit(tangent + normal.cross(tangent) * phase);
        let lateral = normal.cross(direction);
        let length = (1. + 0.28 * vars.length[i]).clamp(0.25, 1.85) * region.length;
        let lift = (0.33 + 0.1 * vars.lift[i]).clamp(0.16, 0.63);
        let bend = vars.bend[i] * 0.19;
        // Preserve the source's rounded phase range of 6.28 radians.
        let twist = vars.twist[i] * (628. / 100.);
        let diameter = region.diameter * (1. + 0.18 * vars.diameter[i]).clamp(0.45, 1.5);
        let fine = maturity(root, vars.strength[i]) > region.coarse;
        let scale = if fine { 1. - 0.86_f32 } else { 1. };
        let thick = if fine { 1. - 0.65_f32 } else { 1. };

        // The original builder saved local f32 offsets. Reconstruct that
        // basis in f64, then evaluate the live skin node group in f32.
        let u = unit(b - a);
        let w = unit(u.cross(c - a));
        let v = w.cross(u);
        let [a, b, c] = tri.map(|p| p.as_vec3());
        let axis_u = (b - a).normalize_or_zero();
        let axis_w = axis_u.cross(c - a).normalize_or_zero();
        let axis_v = axis_w.cross(axis_u);
        let weights = weights.as_vec3();
        let position = a * weights.x + b * weights.y + c * weights.z;
        hair.anchors.push(face.ids);
        hair.weights.push(weights.to_array());
        for (j, ratio) in taper.into_iter().enumerate() {
            let t = j as f64 / 6.;
            let curl = bend * t * t + 0.062 * t * (t * 5.4 + twist).sin();
            let outward = lift * t * (1. - 0.61 * t);
            let offset = length * (direction * t + lateral * curl + normal * outward);
            let d = axis_u * offset.dot(u) as f32
                + axis_v * offset.dot(v) as f32
                + axis_w * offset.dot(w) as f32;
            let p = position + d * scale;
            hair.positions
                .push((Vec3::new(p.x, p.z, -p.y) / 1000.).to_array());
            hair.radii
                .push((diameter * 0.5 * ratio) as f32 * thick / 1000.);
        }
    }
    Ok(hair)
}
