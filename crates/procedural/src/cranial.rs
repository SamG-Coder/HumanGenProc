//! Fit the registered soft tissues to the actual inner table at rest.
//! All intracranial structures sample one angular strain field. A positive
//! radial scale preserves depth order along each ray and cannot fold the
//! fully weighted volume through itself. The rigid skull remains untouched.
use glam::DVec3;
use human_assembly::{Assembly, Mesh};
#[cfg(test)]
mod tests;
mod vault;
use vault::Vault;

// Cubic B-splines on a unit direction lattice. At an 80 mm radius the
// distance between controls is about 4.4 mm, roughly half the atlas grid.
const RES: f64 = 18.0;
const WIDTH: usize = 2 * RES as usize + 5;
const CLEARANCE: f64 = 0.0005;
const REGULARIZATION: f64 = 0.01;

fn point(p: [f32; 3]) -> DVec3 {
    DVec3::from(p.map(f64::from))
}

fn selected(mesh: &Mesh) -> bool {
    if !mesh.layer.starts_with("T07") {
        return false;
    }
    let name = mesh.name.as_str();
    if name.starts_with("Meningeal branch of maxillary nerve")
        || name.contains("nucleus of ")
        || name.starts_with("Nucleus of ")
    {
        return true;
    }
    if !mesh.materials.iter().flatten().any(|m| {
        m.rsplit('|')
            .next()
            .is_some_and(|slot| slot.trim() == "Brain")
    }) {
        return false;
    }
    if [
        "Auditory tube",
        "Cochlea",
        "Lacrimal",
        "Optic",
        "Tympanic membrane",
        "Vestibule",
        "Spinal",
    ]
    .iter()
    .any(|s| name.starts_with(s))
    {
        return false;
    }
    mesh.vertices.iter().any(|p| p[1] > 1.585)
}

fn weight(mesh: &Mesh, y: f64) -> f64 {
    // Keep the inferior medulla and the nerve entries attached below the
    // cranial base. The disconnected inferior hypothalamus samples are
    // outside the head and must not affect the vault constraints.
    let (lo, hi) = if mesh.name.starts_with("Meningeal") {
        (1.5895, 1.6)
    } else {
        (1.576, 1.5865)
    };
    let t = ((y - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

struct Field(Vec<f64>);
impl Field {
    fn new() -> Self {
        Self(vec![0.; WIDTH * WIDTH * WIDTH])
    }
    fn cells(direction: DVec3, mut apply: impl FnMut(usize, f64, f64)) {
        let grid = direction * RES + DVec3::splat(RES + 2.);
        let base = grid.floor();
        let offset = (grid - base).to_array();
        let [cx, cy, cz] = base.to_array().map(|x| x as usize - 1);
        let [sx, sy, sz] = offset.map(|t| {
            let s = 1. - t;
            [
                s * s * s / 6.,
                (4. - 6. * t * t + 3. * t * t * t) / 6.,
                (4. - 6. * s * s + 3. * s * s * s) / 6.,
                t * t * t / 6.,
            ]
        });
        for (k, wz) in sz.iter().enumerate() {
            for (j, wy) in sy.iter().enumerate() {
                let row = ((cz + k) * WIDTH + cy + j) * WIDTH + cx;
                for (i, wx) in sx.iter().enumerate() {
                    let d = DVec3::new(i as f64 - 1., j as f64 - 1., k as f64 - 1.)
                        - DVec3::from(offset);
                    apply(row + i, wx * wy * wz, d.length_squared());
                }
            }
        }
    }
    fn constrain(&mut self, vault: &Vault, delta: DVec3) -> Result<(), String> {
        let radius = delta.length();
        if radius <= f64::EPSILON {
            return Ok(());
        }
        let direction = delta / radius;
        let required = 1. - (vault.distance(direction) - CLEARANCE) / radius;
        if required <= 0. {
            return Ok(());
        }
        if required + REGULARIZATION >= 1. {
            return Err("No usable space inside the cranium".into());
        }
        // For a cubic spline the weighted squared distance to the support
        // nodes is 1/3 per axis. The parabola thus interpolates to exactly
        // the required compression. Taking maxima keeps every constraint.
        Self::cells(direction, |i, _, d| {
            self.0[i] = self.0[i].max(required + REGULARIZATION * (1. - d))
        });
        Ok(())
    }
    fn apply(&self, delta: DVec3, weight: f64) -> DVec3 {
        let mut compression = 0.;
        Self::cells(delta.normalize_or_zero(), |i, w, _| {
            compression += w * self.0[i]
        });
        delta * (1. - weight * compression)
    }
}

fn centre(body: &Assembly) -> Result<DVec3, String> {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for p in body
        .meshes
        .iter()
        .filter(|m| m.name.starts_with("White matter of telencephalon."))
        .flat_map(|m| &m.vertices)
    {
        let p = point(*p);
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let origin = (lo + hi) * 0.5;
    if !origin.is_finite() {
        return Err("Missing cerebral white matter".into());
    }
    Ok(origin)
}

/// Fit the shared T07 ensemble in canonical metres using the rest cranium.
/// Call once, before normals and render subdivision are generated.
pub fn fit(body: &mut Assembly) -> Result<(), String> {
    let skull = body
        .meshes
        .iter()
        .find(|m| m.name == "Cranium")
        .ok_or("Missing cranium")?;
    let origin = centre(body)?;
    let vault = Vault::new(skull, origin)?;
    let mut field = Field::new();
    for m in body.meshes.iter().filter(|m| selected(m)) {
        for &v in &m.vertices {
            let p = point(v);
            if weight(m, p.y) == 1. {
                field.constrain(&vault, p - origin)?
            }
        }
    }
    for m in body.meshes.iter_mut().filter(|m| selected(m)) {
        for i in 0..m.vertices.len() {
            let p = point(m.vertices[i]);
            let w = weight(m, p.y);
            if w != 0. {
                m.vertices[i] = (origin + field.apply(p - origin, w)).as_vec3().to_array();
            }
        }
    }
    Ok(())
}
