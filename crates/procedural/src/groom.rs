//! Complete, ordered rest groom and reusable optional facial guides.
//! Prepare at rest once. Composition switches only reattach the generated
//! beard to its current skin triangles, without sampling the surface again.
use crate::{brows, hair};
use glam::Vec3;
use human_assembly::{Hair, Mesh};
use std::collections::HashMap;

#[cfg(test)]
mod tests;

/// The assembly streams enumerate the 22 regions in ascending name order.
/// Keep the three optional entries dormant in this immutable rest template.
pub fn rest(skin: &Mesh) -> Result<Vec<Hair>, String> {
    let mut banks = hair::generate(skin)?;
    banks.extend(brows::generate(skin)?);
    banks.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    if banks.len() != 22 || !banks.windows(2).all(|pair| pair[0].name < pair[1].name) {
        return Err("Incomplete procedural groom inventory".into());
    }
    Ok(banks)
}

// Local coordinates are measured in source millimetres along a triangle
// frame. The frame follows translation and rotation without stretching the
// beard when a pose changes the size or shape of the supporting triangle.
struct Frame {
    origin: Vec3,
    x: Vec3,
    y: Vec3,
    z: Vec3,
}

impl Frame {
    fn new(mesh: &Mesh, ids: [u32; 3], weights: [f32; 3]) -> Result<Self, String> {
        let ids = ids.map(|id| id as usize);
        if ids.iter().any(|&id| id >= mesh.vertices.len()) {
            return Err("Invalid beard skin index".into());
        }
        let [a, b, c] = ids.map(|id| Vec3::from(mesh.vertices[id]) * 1000.);
        let [u, v, w] = weights;
        let origin = a * u + b * v + c * w;
        let x = (b - a).try_normalize().ok_or("Collapsed beard edge")?;
        let z = x
            .cross(c - a)
            .try_normalize()
            .ok_or("Collapsed beard triangle")?;
        if !origin.is_finite() {
            return Err("Invalid beard root".into());
        }
        Ok(Self {
            origin,
            x,
            y: z.cross(x),
            z,
        })
    }

    fn local(&self, delta: Vec3) -> Vec3 {
        Vec3::new(delta.dot(self.x), delta.dot(self.y), delta.dot(self.z))
    }

    fn point(&self, offset: Vec3) -> [f32; 3] {
        ((self.origin + (self.x * offset.x + self.y * offset.y + self.z * offset.z)) / 1000.)
            .to_array()
    }
}

struct Bank {
    name: String,
    points: usize,
    anchors: Vec<[u32; 3]>,
    weights: Vec<[f32; 3]>,
    radii: Vec<f32>,
    triangles: Vec<usize>,
    local: Vec<Vec3>,
}

/// In-memory controls derived entirely from the supplied rest skin and
/// seed. The reusable cache contains only the three optional regions.
pub struct Beard {
    banks: Vec<Bank>,
}

impl Beard {
    pub fn new(rest_skin: &Mesh) -> Result<Self, String> {
        Self::prepare(rest_skin, hair::beard(rest_skin)?)
    }

    fn prepare(mesh: &Mesh, guides: Vec<Hair>) -> Result<Self, String> {
        // Index just the occupied triangles to check each subsequent pose
        // against the same topology without scanning the whole mesh again.
        let mut faces: HashMap<_, _> = guides
            .iter()
            .flat_map(|g| g.anchors.iter().map(|&ids| (ids, usize::MAX)))
            .collect();
        for (i, face) in mesh.triangles.iter().enumerate() {
            if let Some(id) = faces.get_mut(face) {
                *id = i;
            }
        }
        let mut banks = Vec::with_capacity(guides.len());
        for guide in guides {
            let mut local = Vec::with_capacity(guide.positions.len());
            let mut triangles = Vec::with_capacity(guide.anchors.len());
            for (i, (&ids, &weights)) in guide.anchors.iter().zip(&guide.weights).enumerate() {
                let triangle = faces[&ids];
                if triangle == usize::MAX {
                    return Err("Missing resting beard face".into());
                }
                triangles.push(triangle);
                let frame = Frame::new(mesh, ids, weights)?;
                let strand = &guide.positions[i * guide.points..(i + 1) * guide.points];
                let root = Vec3::from(strand[0]) * 1000.;
                local.extend(
                    strand
                        .iter()
                        .map(|&point| frame.local(Vec3::from(point) * 1000. - root)),
                );
            }
            banks.push(Bank {
                name: guide.name,
                points: guide.points,
                anchors: guide.anchors,
                weights: guide.weights,
                radii: guide.radii,
                triangles,
                local,
            });
        }
        Ok(Self { banks })
    }

    /// Replace only the optional banks in a working groom, which may already
    /// be active from an earlier pose. Check all posed frames before changing
    /// any output. Reuse destination capacity on repeated activations.
    pub fn activate(&self, posed_skin: &Mesh, guides: &mut [Hair]) -> Result<(), String> {
        let mut targets = Vec::with_capacity(self.banks.len());
        let mut frames = Vec::with_capacity(self.banks.iter().map(|b| b.anchors.len()).sum());
        for bank in &self.banks {
            let mut matches = guides
                .iter()
                .enumerate()
                .filter(|(_, g)| g.name == bank.name);
            let (target, g) = matches.next().ok_or("Missing procedural beard region")?;
            if matches.next().is_some() || g.points != bank.points {
                return Err("Invalid procedural beard region".into());
            }
            targets.push(target);
            for (i, &ids) in bank.anchors.iter().enumerate() {
                if posed_skin.triangles.get(bank.triangles[i]) != Some(&ids) {
                    return Err("Beard skin topology changed".into());
                }
                frames.push(Frame::new(posed_skin, ids, bank.weights[i])?);
            }
        }
        let mut frames = frames.into_iter();
        for (index, bank) in targets.into_iter().zip(&self.banks) {
            let guide = &mut guides[index];
            guide.anchors.clone_from(&bank.anchors);
            guide.weights.clone_from(&bank.weights);
            guide.radii.clone_from(&bank.radii);
            guide.positions.clear();
            guide.positions.reserve(bank.local.len());
            for offsets in bank.local.chunks_exact(bank.points) {
                let frame = frames
                    .next()
                    .expect("validated one frame per generated strand");
                guide
                    .positions
                    .extend(offsets.iter().map(|&delta| frame.point(delta)));
            }
        }
        Ok(())
    }
}
