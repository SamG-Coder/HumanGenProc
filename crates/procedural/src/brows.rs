//! Brow and eyelash rules from strand_gen.py and the live skin attachment
//! in groom.py. Evaluate in Blender XYZ millimetres, export in canonical metres.
mod surface;
#[cfg(test)]
mod tests;

use crate::sampling::Rng;
use glam::DVec3;
use human_assembly::{Hair, Mesh};
use surface::{Anchor, Face, Lid};

/// Rebuild the six active brow and eyelash banks from the rest skin alone.
/// The host must retain both open lid rims and their two-millimetre margins.
pub fn generate(skin: &Mesh) -> Result<Vec<Hair>, String> {
    let face = Face::new(skin)?;
    let mut rng = Rng::new();
    let mut regions = Vec::with_capacity(6);
    for (side, sign) in [("L", 1.), ("R", -1.)] {
        let [lower, upper] = face.lids(sign)?;
        for (lid, high) in [(&lower, false), (&upper, true)] {
            regions.push(lashes(&face, lid, &mut rng, side, sign, high)?);
        }
        regions.push(brow(&face, &mut rng, side, sign, lower.inner_x())?);
    }
    Ok(regions)
}

/// Melanin in the study's two brow and four lash materials.
pub fn melanin(name: &str) -> Option<f32> {
    match name {
        "Brow L" | "Brow R" => Some(0.70),
        "Lower lashes L" | "Upper lashes L" | "Lower lashes R" | "Upper lashes R" => Some(0.76),
        _ => None,
    }
}

fn region(name: String, points: usize, count: usize) -> Hair {
    Hair {
        name,
        points,
        positions: Vec::with_capacity(points * count),
        radii: Vec::with_capacity(points * count),
        anchors: Vec::with_capacity(count),
        weights: Vec::with_capacity(count),
    }
}

// strand_gen saves a local f32 offset for each point. The node group
// evaluates the host frame and the weighted root a second time in f32.
fn attach(
    hair: &mut Hair,
    face: &Face,
    anchor: Anchor,
    offsets: &[DVec3],
    diameter: f64,
) -> Result<(), String> {
    let [a, b, c] = anchor.ids.map(|id| face.vertices[id as usize]);
    let u = (b - a).normalize();
    let w = u.cross(c - a).normalize();
    let frame = [u, w.cross(u), w];
    let [a, b, c] = [a, b, c].map(|p| p.as_vec3());
    // Divide by the f32 length to match the rounding of the live attachment.
    let unit = |p: glam::Vec3| p / p.length();
    let u = unit(b - a);
    let w = unit(u.cross(c - a));
    let v = w.cross(u);
    let weights = anchor.weights.as_vec3();
    let root = a * weights.x + b * weights.y + c * weights.z;
    hair.anchors.push(anchor.ids);
    hair.weights.push(weights.to_array());
    for (i, &offset) in offsets.iter().enumerate() {
        let [x, y, z] = frame.map(|axis| axis.dot(offset) as f32);
        let p = root + (u * x + v * y + w * z);
        if !p.is_finite() {
            return Err(format!("Degenerate attachment for {}", hair.name));
        }
        hair.positions
            .push([p.x / 1000., p.z / 1000., -p.y / 1000.]);
        let t = i as f64 / (hair.points - 1) as f64;
        let taper = 0.035 + 0.965 * (1. - t.powf(2.25)).powf(0.82);
        hair.radii.push((diameter * 0.5 * taper) as f32 / 1000.);
    }
    Ok(())
}

fn lashes(
    face: &Face,
    lid: &Lid,
    rng: &mut Rng,
    side: &str,
    sign: f64,
    upper: bool,
) -> Result<Hair, String> {
    let (label, rows, n, active, length, diameter, up) = if upper {
        ("Upper", 5, 5 * 36, 125, 8.15, 0.087, 1.)
    } else {
        ("Lower", 3, 3 * 39, 78, 4.65, 0.065, -1.)
    };
    let mut hair = region(format!("{label} lashes {side}"), 10, active);
    // NumPy draws one whole field before advancing to the next field.
    // Sample inactive candidates too, including the maturity field.
    let along = rng.randoms(n);
    let across = rng.randoms(n);
    let lengths = rng.normals(n);
    let fans = rng.normals(n);
    let angles = rng.normals(n);
    let curls = rng.normals(n);
    let widths = rng.normals(n);
    let order = rng.permutation(n);
    let _ = rng.randoms(n);
    for i in 0..n {
        if order[i] >= active {
            continue;
        }
        let s = (i as f64 + along[i]) / n as f64;
        let depth = ((i % rows) as f64 + 0.28 + 0.44 * across[i]) / rows as f64 * 0.42;
        let anchor = lid.anchor(face, s, depth)?;
        let len = length
            * (0.50 + 0.55 * (s * std::f64::consts::PI).sin().powf(0.65))
            * (1. + lengths[i] * 0.135).clamp(0.56, 1.25);
        let fan = sign * ((s - 0.43) * 1.42 + 0.10 * fans[i] + 0.105 * (51. * s).sin());
        let angle = if upper {
            0.08 + 0.13 * angles[i]
        } else {
            0.29 + 0.12 * angles[i]
        };
        let curl = (if upper { 1.10 } else { 0.73 }) + 0.17 * curls[i];
        let mut path = [DVec3::ZERO; 10];
        for j in 1..path.len() {
            let t = j as f64 / 9.;
            let a = angle + curl * t;
            let x = fan * (0.4 + 1.08 * t) + sign * 0.14 * (62. * s).sin() * t;
            let dir = DVec3::new(x, -a.cos(), up * a.sin()).normalize();
            path[j] = path[j - 1] + dir * len / 9.;
        }
        attach(
            &mut hair,
            face,
            anchor,
            &path,
            (diameter + widths[i] * 0.011).clamp(0.035, 0.116),
        )?;
    }
    Ok(hair)
}

fn brow(face: &Face, rng: &mut Rng, side: &str, sign: f64, inner_x: f64) -> Result<Hair, String> {
    let n = 600;
    let mut hair = region(format!("Brow {side}"), 9, n);
    let along = rng.betas(1.4, 1.55, n);
    let across = rng.betas(1.7, 1.7, n);
    let dx = rng.normals(n);
    let dz = rng.normals(n);
    let dirs = rng.normals(n);
    let lengths = rng.normals(n);
    let tips = rng.normals(n);
    let lifts = rng.normals(n);
    let bends = rng.normals(n);
    let widths = rng.normals(n);
    let priority = rng.randoms(n);
    let _ = rng.randoms(n);
    for i in 0..n {
        if priority[i] as f32 * 100. > 67. {
            continue;
        }
        let u = along[i];
        let band = across[i] * 2. - 1.;
        let x = inner_x - 4. + 44. * u + 0.35 * dx[i];
        let z = 1597.73 + 17.3 + 3.4 * (3.35 * u).sin() - 2.8 * u.powi(4)
            + band * (5.1 - 2.85 * u.powi(2))
            + 0.29 * dz[i];
        let anchor = face.cast(x * sign, z)?;
        let root = anchor.blend(&face.vertices);
        let normal = anchor.blend(&face.normals).normalize();
        let tangent = |d: DVec3| (d - normal * d.dot(normal)).normalize();
        let h = (-(u / 0.16).powi(2)).exp();
        let dir = tangent(DVec3::new(
            sign * (1. - 0.56 * h),
            0.,
            0.98 * h - 0.68 * band - 0.43 * u.powi(3) + 0.105 * dirs[i],
        ));
        let cross = normal.cross(dir);
        let len = (7.25 + lengths[i] * 1.25 - 1.65 * u.powi(3)).clamp(3.3, 12.);
        let tip = tangent(DVec3::new(
            sign,
            0.,
            -0.09 - 0.56 * u.powi(2) + 0.12 * tips[i],
        ));
        let mut path = [DVec3::ZERO; 9];
        let mut offset = DVec3::ZERO;
        for (j, point) in path.iter_mut().enumerate().skip(1) {
            let t = j as f64 / 8.;
            offset += (dir * (1. - t) + tip * t).normalize() * len / 8.;
            *point = offset
                + normal * (len * t * (0.30 + 0.055 * lifts[i] - 0.22 * t))
                + cross * (bends[i] * 0.26 * t * t);
            // Follow the convex forehead without sinking the turning shafts.
            let p = root + *point;
            let hit = face.cast(p.x, p.z)?.blend(&face.vertices);
            point.y = point.y.min(hit.y - 0.09 * t - root.y);
        }
        attach(
            &mut hair,
            face,
            anchor,
            &path,
            (0.081 + widths[i] * 0.013).clamp(0.035, 0.118),
        )?;
    }
    Ok(hair)
}
