//! Whole-body snapshots. Partial mesh streams replace positions on the frozen base,
//! so two files must never be overlaid on the same imported assembly.

use super::{Assembly, SKIN, triplet};

mod guide_replay;
mod preview;
mod surface_recipe;
pub(crate) mod surface_replay;
pub use preview::{Preview, preview, preview_reader};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::OnceLock};
#[cfg(not(target_arch = "wasm32"))]
pub use surface_recipe::verify_surface_recipe;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    meshes: Vec<usize>,
    bytes: usize,
    sha256: String,
}

fn table() -> &'static BTreeMap<&'static str, Entry> {
    static TABLE: OnceLock<BTreeMap<&str, Entry>> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("states.json")).expect("invalid embedded state table")
    })
}

// All 20 non-rest captures have the same four surfaces followed by the
// same number of guide positions. Motion and gaze have different layouts.
pub const COMPOSITION_BYTES: usize = SURFACE_RECIPE_BYTES + 1_433_542 * 12;

fn composition(key: &str) -> Option<(&'static str, Entry)> {
    const PINS: [(&str, &str); 20] = include!(concat!(env!("OUT_DIR"), "/composition_pins.rs"));
    let &(key, sha256) = PINS.iter().find(|&&(name, _)| name == key)?;
    Some((
        key,
        Entry {
            meshes: PRESET_IDS.to_vec(),
            bytes: COMPOSITION_BYTES,
            sha256: sha256.to_owned(),
        },
    ))
}

/// Return only keys backed by reviewed, pinned captures.
pub fn keys() -> Vec<&'static str> {
    table().keys().copied().collect()
}

/// Expected transport size for discovering locally installed captures.
pub fn state_bytes(key: &str) -> Option<u64> {
    table().get(key).map(|entry| entry.bytes as u64)
}

/// On any error the input is unchanged. Import a fresh base to switch states.
pub fn apply(body: &mut Assembly, key: &str, bytes: &[u8]) -> Result<(), String> {
    let (&key, entry) = table().get_key_value(key).ok_or("Unknown assembly state")?;
    replace(body, key, entry, bytes)
}

/// Ordered mesh IDs whose positions differ from the verified rest body.
pub fn changed(key: &str) -> Option<&'static [usize]> {
    table().get(key).map(|e| e.meshes.as_slice())
}

fn replace(
    body: &mut Assembly,
    key: &'static str,
    entry: &Entry,
    bytes: &[u8],
) -> Result<(), String> {
    if body.state_key.is_some() || body.quality_applied {
        return Err("A state requires a freshly loaded assembly".into());
    }
    if body.sparse_tissues && entry.meshes != PRESET_IDS {
        return Err("Only complete composition states fit an editable assembly".into());
    }
    let Positions {
        meshes: replacements,
        groom,
    } = decode(body, entry, bytes)?;
    for (&i, vertices) in entry.meshes.iter().zip(replacements) {
        body.meshes[i].vertices = vertices;
    }
    for (region, positions) in body.hair.iter_mut().zip(groom) {
        region.positions = positions;
    }
    body.state_key = Some(key);
    Ok(())
}

struct Positions {
    meshes: Vec<Vec<[f32; 3]>>,
    groom: Vec<Vec<[f32; 3]>>,
}

fn decode(body: &Assembly, entry: &Entry, bytes: &[u8]) -> Result<Positions, String> {
    if crate::editable::is_exterior(body) {
        return Err("Load the rest adipose shell before a full capture".into());
    }
    if bytes.len() != entry.bytes || format!("{:x}", Sha256::digest(bytes)) != entry.sha256 {
        return Err("Unrecognised state payload".into());
    }
    decode_verified(body, entry, bytes, GroomInput::Captured)
}

enum GroomInput {
    Captured,
    ProjectRest,
}

// Called only after the matching full-stream, surface or exterior digest check.
fn decode_verified(
    body: &Assembly,
    entry: &Entry,
    bytes: &[u8],
    groom_input: GroomInput,
) -> Result<Positions, String> {
    if !entry.meshes.windows(2).all(|w| w[0] < w[1]) {
        return Err("Out-of-order state mesh IDs".into());
    }
    // All allocations and checks precede the first change to the visible assembly.
    let mut source = bytes;
    let mut read = |n: usize, superseded: bool| -> Result<Vec<[f32; 3]>, String> {
        let (data, rest) = source
            .split_at_checked(n.checked_mul(12).ok_or("State position count overflow")?)
            .ok_or("Incomplete position stream")?;
        source = rest;
        // Motion streams also include base positions for meshes upgraded
        // to render detail. Check them without allocating discarded arrays.
        if superseded {
            if !data
                .chunks_exact(4)
                .all(|b| f32::from_le_bytes(b.try_into().unwrap()).abs() < 5.)
            {
                return Err("Invalid state coordinate".into());
            }
            return Ok(Vec::new());
        }
        let points: Vec<_> = data
            .chunks_exact(12)
            .map(|b| triplet(b.try_into().unwrap()).map(f32::from_bits))
            .collect();
        if !points.iter().flatten().all(|x| x.abs() < 5.) {
            return Err("Invalid state coordinate".into());
        }
        Ok(points)
    };
    let mut replacements = Vec::with_capacity(entry.meshes.len());
    for &index in &entry.meshes {
        let mesh = body.meshes.get(index).ok_or("Missing state mesh")?;
        replacements.push(read(mesh.original_vertices, !mesh.normals.is_empty())?);
    }
    let sk = body
        .meshes
        .iter()
        .position(|m| m.name == SKIN)
        .ok_or("Missing skin surface")?;
    let skin = match entry.meshes.binary_search(&sk) {
        Ok(i) => &replacements[i],
        Err(_) => &body.meshes[sk].vertices,
    };
    let mut groom = Vec::with_capacity(body.hair.len());
    for region in &body.hair {
        let positions = match groom_input {
            GroomInput::Captured => read(region.positions.len(), false)?,
            GroomInput::ProjectRest => {
                let rest = &body.meshes[sk].vertices;
                check_roots(region, &region.positions, rest)?;
                guide_replay::generate(rest, skin, region)?
            }
        };
        check_roots(region, &positions, skin)?;
        groom.push(positions);
    }
    if !source.is_empty() {
        return Err("Trailing state positions".into());
    }
    Ok(Positions {
        meshes: replacements,
        groom,
    })
}

fn check_roots(
    region: &super::Hair,
    positions: &[[f32; 3]],
    skin: &[[f32; 3]],
) -> Result<(), String> {
    if region.points < 2
        || region.anchors.len() != region.weights.len()
        || region.anchors.len().checked_mul(region.points) != Some(positions.len())
    {
        return Err("Unexpected hair layout".into());
    }
    for (i, (&ids, w)) in region.anchors.iter().zip(&region.weights).enumerate() {
        let root = positions[i * region.points];
        let mut delta = root.map(f64::from);
        for (id, &weight) in ids.into_iter().zip(w) {
            let v = skin.get(id as usize).ok_or("Invalid guide anchor")?;
            for axis in 0..3 {
                delta[axis] -= f64::from(weight) * f64::from(v[axis]);
            }
        }
        let error2 = delta.iter().map(|x| x * x).sum::<f64>();
        if !error2.is_finite() || error2 > 1e-12 {
            return Err(format!(
                "{} strand {i} exceeds 1 micron root tolerance",
                region.name
            ));
        }
    }
    Ok(())
}

/// Every rest composition snapshot completely replaces these four surfaces
/// and all hair positions. A pose or an eye capture cannot use this path.
pub(super) const PRESET_IDS: &[usize] = &[57, 1000, 1001, 1652];

/// Decoded composition transports. The caller removes any recipe header
/// before staging and chooses the matching variant explicitly.
pub enum Composition {
    /// Full evaluated coordinates, or an empty buffer for the rest state.
    Captured(Vec<u8>),
    /// HGPRCP01, including all original guide corrections.
    Generated(Vec<u8>),
    /// Experimental HGPRCP02 prefix. No guide words follow the surfaces.
    /// Attach the locally generated rest banks without capture corrections.
    Surface(Vec<u8>),
    /// Independent T11/T09 suffix of HGPRCP02. The two T02 shells are
    /// absent until the corresponding adipose recipe has been verified.
    Exterior(Vec<u8>),
}

/// Version of the surface and attachment equations, independent of compression.
pub const RECIPE_MAGIC: &[u8; 8] = b"HGPRCP01";

/// Experimental transport for the four surfaces alone. Leave the header
/// outside the compressed stream and strip it before staging.
pub const SURFACE_RECIPE_MAGIC: &[u8; 8] = b"HGPRCP02";
pub const SURFACE_RECIPE_BYTES: usize = 407_459 * 12;
pub const ADIPOSE_RECIPE_BYTES: usize = 2 * surface_replay::SHELL * 12;
pub const EXTERIOR_RECIPE_BYTES: usize = SURFACE_RECIPE_BYTES - ADIPOSE_RECIPE_BYTES;

/// Split an expanded HGPRCP02 recipe, excluding its header, into exterior
/// and adipose corrections. Verify the exterior at staging and the original
/// four-surface digest when restoring the shell.
pub fn split_surface_recipe(recipe: &[u8]) -> Result<(&[u8], &[u8]), String> {
    if recipe.len() != SURFACE_RECIPE_BYTES {
        return Err("Invalid composition recipe length".into());
    }
    let (adipose, exterior) = recipe.split_at(ADIPOSE_RECIPE_BYTES);
    Ok((exterior, adipose))
}

fn recipe_percent(key: &str) -> Result<u8, String> {
    key.strip_prefix("fat/")
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|p| (13..=32).contains(p))
        .ok_or_else(|| "Unknown composition recipe".into())
}

// Retaining both T11 linings as well as T09 lets us check the original
// four-surface digest when the remaining T02 corrections arrive later.
struct CommittedSurfaces {
    key: &'static str,
    vertices: [Vec<[f32; 3]>; PRESET_IDS.len()],
}

impl CommittedSurfaces {
    fn swap(&mut self, body: &mut Assembly) {
        for (&id, vertices) in PRESET_IDS.iter().zip(&mut self.vertices) {
            std::mem::swap(&mut body.meshes[id].vertices, vertices);
        }
    }
}

pub struct Presets {
    scratch: Assembly,
    /// Only populated while a non-rest preset is staged. The original
    /// vectors are moved here, never cloned, and returned by release().
    rest: Option<Positions>,
    committed: Option<CommittedSurfaces>,
}

impl Presets {
    /// Move a checked editable pack into the composition workspace, keeping
    /// exactly one copy of topology, guide data, rest positions and samples.
    pub fn from_editable(body: Assembly) -> Result<Self, String> {
        if !body.sparse_tissues
            || body.state_key.is_some()
            || body.quality_applied
            || body.meshes.len() != 2164
            || body.hair.len() != 22
            || body.hair.iter().map(|g| g.anchors.len()).sum::<usize>() != 204_380
            || body.skin_attributes.is_none()
            || body.tissue_attributes.is_none()
        {
            return Err("Expected a complete unposed editable body".into());
        }
        Ok(Self {
            scratch: body,
            rest: None,
            committed: None,
        })
    }

    /// Retain original topology only for the affected layers. Keep mesh IDs,
    /// layer names and original slot counts to address the tissue samples.
    pub fn capture(base: &Assembly) -> Result<Self, String> {
        if base.state_key.is_some() || base.quality_applied || base.meshes.len() != 2164 {
            return Err("Composition requires the original assembly".into());
        }
        let meshes = base
            .meshes
            .iter()
            .enumerate()
            .map(|(i, m)| {
                if PRESET_IDS.contains(&i) {
                    return m.clone();
                }
                crate::Mesh {
                    name: m.name.clone(),
                    layer: m.layer.clone(),
                    original_vertices: m.original_vertices,
                    original_slots: m.original_slots,
                    original_triangles: m.original_triangles,
                    normals: vec![],
                    vertices: vec![],
                    triangles: vec![],
                    polygon_indices: vec![],
                    material_slots: vec![],
                    materials: vec![],
                }
            })
            .collect();
        Ok(Self {
            scratch: Assembly {
                meshes,
                sparse_tissues: base.sparse_tissues,
                hair: base.hair.clone(),
                skin_attributes: None,
                tissue_attributes: None,
                render_tissue_attributes: None,
                state_key: None,
                retessellated: Vec::new(),
                quality_applied: false,
            },
            rest: None,
            committed: None,
        })
    }

    /// Move the current editable positions into the display state after a
    /// successful upload. At rest these already live in the template.
    /// Call release() instead on failure to preserve the previous composition.
    pub fn commit_surfaces(&mut self) {
        self.committed = self.scratch.state_key.map(|key| CommittedSurfaces {
            key,
            vertices: std::array::from_fn(|i| {
                std::mem::take(&mut self.scratch.meshes[PRESET_IDS[i]].vertices)
            }),
        });
        self.release();
    }

    /// The rest shell and its tissue samples are shared by every composition.
    pub fn adipose_rest_ready(&self) -> bool {
        let mesh = &self.scratch.meshes[PRESET_IDS[0]];
        !mesh.triangles.is_empty() && mesh.triangles.len() == mesh.original_triangles
    }

    /// Only the last successful composition can own a posed T02 shell.
    pub fn adipose_ready(&self) -> bool {
        self.adipose_rest_ready()
            && self
                .committed
                .as_ref()
                .is_none_or(|current| !current.vertices[0].is_empty())
    }

    /// Restore the rest template once. A stale or damaged delta cannot replace
    /// the displayed composition. A verified rest template survives a failed
    /// delta so retrying the reveal requires only the missing corrections.
    pub fn restore_adipose(
        &mut self,
        key: &str,
        rest: Option<Vec<u8>>,
        mut delta: Vec<u8>,
    ) -> Result<(), String> {
        let expected = self.committed.as_ref().map_or("", |current| current.key);
        if self.rest.is_some() || key != expected {
            return Err("The composition changed while loading adipose".into());
        }
        let size = if key.is_empty() {
            0
        } else {
            ADIPOSE_RECIPE_BYTES
        };
        if delta.len() != size {
            return Err("Unexpected adipose recipe size".into());
        }
        match (self.adipose_rest_ready(), rest) {
            (true, None) => {}
            (false, Some(mut bytes)) => {
                crate::editable::restore_adipose(&mut self.scratch, &mut bytes)?;
            }
            _ => return Err("Missing or duplicate rest adipose shell".into()),
        }
        if let Some(current) = &mut self.committed {
            surface_recipe::restore_adipose(&self.scratch, current, &mut delta)?;
        }
        Ok(())
    }

    /// Borrow the verified, posed surfaces against the original topology and
    /// samples. Return the original arrays to scratch before any subsequent
    /// composition edit, including on error. Hair remains at rest.
    pub fn with_adipose<T>(
        &mut self,
        render: impl FnOnce(&Assembly) -> Result<T, String>,
    ) -> Result<T, String> {
        if self.rest.is_some() {
            return Err("Finish staging before requesting the adipose layer".into());
        }
        if !self.adipose_ready() {
            return Err("The current adipose layer is not loaded".into());
        }
        let Some(current) = &mut self.committed else {
            return render(&self.scratch);
        };
        current.swap(&mut self.scratch);
        self.scratch.state_key = Some(current.key);
        let result = render(&self.scratch);
        self.scratch.state_key = None;
        current.swap(&mut self.scratch);
        result
    }

    /// After GPU upload the staged positions are disposable. The returned
    /// guide banks from stage() remain owned by the editor.
    pub fn release(&mut self) {
        if let Some(rest) = self.rest.take() {
            for (&id, vertices) in PRESET_IDS.iter().zip(rest.meshes) {
                self.scratch.meshes[id].vertices = vertices;
            }
            for (bank, points) in self.scratch.hair.iter_mut().zip(rest.groom) {
                bank.positions = points;
            }
            self.scratch.state_key = None;
        }
    }

    /// Retain the verified surface samples in the rest template as well as
    /// the sparse composition workspace. No render-only samples are needed
    /// here because composition changes only viewport-resolution surfaces.
    pub fn copy_samples(&mut self, uploaded: &Assembly) {
        self.scratch
            .skin_attributes
            .clone_from(&uploaded.skin_attributes);
        self.scratch
            .tissue_attributes
            .clone_from(&uploaded.tissue_attributes);
    }

    /// Return a just-uploaded composition to its verified rest template.
    /// Call before activating the dormant beard banks, at either detail level.
    pub fn restore_base(&self, base: &mut Assembly) -> Result<(), String> {
        let Some(key) = base.state_key else {
            return Ok(());
        };
        let original_mesh = |n: usize| match &self.rest {
            Some(p) => &p.meshes[n],
            None => &self.scratch.meshes[PRESET_IDS[n]].vertices,
        };
        let original_bank = |n: usize| match &self.rest {
            Some(p) => &p.groom[n],
            None => &self.scratch.hair[n].positions,
        };
        if !key.starts_with("fat/")
            || changed(key) != Some(PRESET_IDS)
            || base.meshes.len() != self.scratch.meshes.len()
            || PRESET_IDS.iter().enumerate().any(|(n, &i)| {
                base.meshes[i].vertices.len() != original_mesh(n).len()
                    || !base.meshes[i].normals.is_empty()
            })
            || base.hair.len() != self.scratch.hair.len()
            || base
                .hair
                .iter()
                .enumerate()
                .any(|(n, g)| g.positions.len() != original_bank(n).len())
        {
            return Err("Expected an original rest composition".into());
        }
        for (n, &i) in PRESET_IDS.iter().enumerate() {
            base.meshes[i].vertices.copy_from_slice(original_mesh(n));
        }
        for (n, g) in base.hair.iter_mut().enumerate() {
            g.positions.copy_from_slice(original_bank(n));
        }
        base.state_key = None;
        Ok(())
    }

    /// Transfer the verified base samples after the initial GPU upload.
    pub fn take_samples(&mut self, uploaded: &mut Assembly) {
        self.scratch.skin_attributes = uploaded.skin_attributes.take();
        self.scratch.tissue_attributes = uploaded.tissue_attributes.take();
    }

    // Encode from the outside in. Guide corrections depend on the final
    // skin, so decoding must reconstruct the skin before touching the groom.
    fn transform_recipe(
        &mut self,
        key: &str,
        bytes: &mut [u8],
        encode: bool,
    ) -> Result<(), String> {
        self.release();
        let (_, entry) = composition(key)
            .filter(|(_, e)| e.bytes == bytes.len())
            .ok_or("Invalid composition recipe layout")?;
        let percent = recipe_percent(key)?;
        if encode && format!("{:x}", Sha256::digest(&*bytes)) != entry.sha256 {
            return Err("Unrecognised source composition".into());
        }
        let body = &self.scratch;
        let mut end = 0;
        for &id in PRESET_IDS {
            let count = body
                .meshes
                .get(id)
                .ok_or("Missing recipe mesh")?
                .vertices
                .len();
            if count == 0 || count > (bytes.len() - end) / 12 {
                return Err("Invalid composition surface lengths".into());
            }
            end += count * 12;
        }
        let skin = &body.meshes[*PRESET_IDS.last().unwrap()];
        if skin.name != SKIN {
            return Err("Missing composition skin".into());
        }
        let (surfaces, guides) = bytes.split_at_mut(end);
        let first = end - skin.vertices.len() * 12;
        if encode {
            guide_replay::transform(body, &surfaces[first..], guides, true)?;
            surface_replay::transform(body, surfaces, true, percent)
        } else {
            surface_replay::transform(body, surfaces, false, percent)?;
            guide_replay::transform(body, &surfaces[first..], guides, false)
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode_recipe(&mut self, key: &str, capture: &mut [u8]) -> Result<(), String> {
        self.transform_recipe(key, capture, true)
    }

    /// Reconstruct in a disposable input buffer. Verify the corresponding
    /// full capture or four-surface digest and every attachment before swapping.
    /// For Surface or Exterior, pass an empty beard slice and activate the
    /// returned banks separately from the immutable rest template.
    pub fn stage_composition(
        &mut self,
        key: &str,
        input: Composition,
        beard: &[u8],
    ) -> Result<(&Assembly, Vec<super::Hair>), String> {
        let exterior = matches!(input, Composition::Exterior(_));
        match input {
            Composition::Captured(bytes) => self.stage(key, &bytes, beard),
            Composition::Generated(mut recipe) => {
                self.transform_recipe(key, &mut recipe, false)?;
                self.stage(key, &recipe, beard)
            }
            Composition::Surface(mut recipe) | Composition::Exterior(mut recipe) => {
                self.release();
                if !beard.is_empty() {
                    return Err("Generate dormant beard banks after staging surfaces".into());
                }
                let (key, locations) =
                    surface_recipe::decode(&self.scratch, key, &mut recipe, exterior)?;
                self.install(key, locations);
                self.guides(&[])
            }
        }
    }

    /// Stage into private scratch. Returned guides include the optional
    /// beard banks. The GPU update receives the original dormant banks.
    pub fn stage(
        &mut self,
        key: &str,
        bytes: &[u8],
        beard: &[u8],
    ) -> Result<(&Assembly, Vec<super::Hair>), String> {
        self.release();
        let body = &mut self.scratch;
        if !key.is_empty() || !bytes.is_empty() {
            let (key, entry) = composition(key).ok_or("Not a complete composition preset")?;
            let locations = decode(body, &entry, bytes)?;
            self.install(key, locations);
        }
        self.guides(beard)
    }

    fn install(&mut self, key: &'static str, mut locations: Positions) {
        let body = &mut self.scratch;
        for (&id, vertices) in PRESET_IDS.iter().zip(&mut locations.meshes) {
            std::mem::swap(&mut body.meshes[id].vertices, vertices);
        }
        for (bank, points) in body.hair.iter_mut().zip(&mut locations.groom) {
            std::mem::swap(&mut bank.positions, points);
        }
        body.state_key = Some(key);
        self.rest = Some(locations);
    }

    fn guides(&mut self, beard: &[u8]) -> Result<(&Assembly, Vec<super::Hair>), String> {
        let body = &self.scratch;
        let mut guides = body.hair.clone();
        if !beard.is_empty()
            && let Err(error) = super::beard::activate_guides(&body.meshes, &mut guides, beard)
        {
            self.release();
            return Err(error);
        }
        Ok((&self.scratch, guides))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires private assembly and states"]
    fn composition_recipes_regenerate_every_capture_and_recover_after_corruption() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let body = crate::load_reader(
            &std::fs::read_to_string(root.join("assembly/manifest.json")).unwrap(),
            std::fs::File::open(root.join("assembly/data.bin")).unwrap(),
        )
        .unwrap();
        let mut presets = Presets::capture(&body).unwrap();
        drop(body);
        for percent in 13..=32 {
            let key = format!("fat/{percent}");
            let mut input = std::fs::read(root.join(format!("{key}.bin"))).unwrap();
            presets.encode_recipe(&key, &mut input).unwrap();
            if percent == 14 {
                assert!(
                    presets
                        .stage_composition("eyes/down", Composition::Generated(input.clone()), &[])
                        .is_err()
                );
                let mut changed = input.clone();
                *changed.last_mut().unwrap() ^= 1;
                assert!(
                    presets
                        .stage_composition(&key, Composition::Generated(changed), &[])
                        .is_err()
                );
                assert!(presets.scratch.state_key.is_none());
            }
            let (body, _) = presets
                .stage_composition(&key, Composition::Generated(input), &[])
                .unwrap();
            assert_eq!(body.state_key(), Some(key.as_str()));
        }
        presets.release();
        assert!(presets.scratch.state_key.is_none());
    }

    #[test]
    #[ignore = "requires private assembly and states"]
    fn pinned_states() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let m = std::fs::read_to_string(dir.join("assembly/manifest.json")).unwrap();
        for key in keys() {
            let mut body = crate::load_reader(
                &m,
                std::fs::File::open(dir.join("assembly/data.bin")).unwrap(),
            )
            .unwrap();
            let data = std::fs::read(dir.join(format!("{key}.bin"))).unwrap();
            apply(&mut body, key, &data).unwrap();
            assert!(apply(&mut body, key, &data).is_err());
            println!("{key} verified");
        }
    }

    #[test]
    #[ignore = "requires private assembly and states"]
    fn sparse_presets_match_absolute_captures_and_restore_rest() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let m = std::fs::read_to_string(dir.join("assembly/manifest.json")).unwrap();
        let mut base = crate::load_reader(
            &m,
            std::fs::File::open(dir.join("assembly/data.bin")).unwrap(),
        )
        .unwrap();
        let mut presets = Presets::capture(&base).unwrap();
        assert!(presets.stage("eyes/rest", &[], &[]).is_err());
        let expected: Vec<_> = PRESET_IDS
            .iter()
            .map(|&id| base.meshes[id].vertices.clone())
            .collect();
        let rest = base.hair.clone();
        let mut last = None;
        for key in ["fat/13", "fat/32", "fat/17"] {
            let mut bytes = std::fs::read(dir.join(format!("{key}.bin"))).unwrap();
            base.state_key = None;
            apply(&mut base, key, &bytes).unwrap();
            bytes[0] ^= 1;
            assert!(presets.stage(key, &bytes, &[]).is_err());
            // Failed staging must preserve the previous displayed composition.
            presets
                .with_adipose(|body| {
                    assert_eq!(body.state_key(), last);
                    Ok(())
                })
                .unwrap();
            bytes[0] ^= 1;
            let (patch, guides) = presets.stage(key, &bytes, &[]).unwrap();
            for &i in PRESET_IDS {
                assert_eq!(patch.meshes[i].vertices, base.meshes[i].vertices);
            }
            for (g, r) in guides.iter().zip(&base.hair) {
                assert_eq!(g.positions, r.positions);
            }
            let positions = PRESET_IDS
                .iter()
                .map(|&id| patch.meshes[id].vertices.as_ptr())
                .collect::<Vec<_>>();
            presets.commit_surfaces();
            last = Some(key);
            assert!(
                presets
                    .with_adipose::<()>(|_| Err("Failed upload".into()))
                    .is_err()
            );
            presets
                .with_adipose(|body| {
                    assert_eq!(body.state_key(), last);
                    for (&id, ptr) in PRESET_IDS.iter().zip(positions) {
                        assert_eq!(body.meshes[id].vertices.as_ptr(), ptr);
                        assert_eq!(body.meshes[id].vertices, base.meshes[id].vertices);
                    }
                    Ok(())
                })
                .unwrap();
            assert!(presets.scratch.state_key().is_none());
        }
        let (patch, guides) = presets.stage("", &[], &[]).unwrap();
        for (&i, original) in PRESET_IDS.iter().zip(expected) {
            assert_eq!(patch.meshes[i].vertices, original);
        }
        for (g, r) in guides.iter().zip(&rest) {
            assert_eq!(g.positions, r.positions);
        }
        presets.commit_surfaces();
        assert!(presets.committed.is_none());
    }

    #[test]
    fn composition_layout_and_pins_match_the_complete_archive() {
        let mut count = 0;
        for (&key, expected) in table() {
            if !key.starts_with("fat/") {
                assert!(composition(key).is_none());
                continue;
            }
            let (name, actual) = composition(key).unwrap();
            assert_eq!(name, key);
            assert_eq!(actual.meshes, expected.meshes);
            assert_eq!(actual.bytes, expected.bytes);
            assert_eq!(actual.sha256, expected.sha256);
            count += 1;
        }
        assert_eq!(count, 20);
        for key in ["", "fat/12", "fat/013", "fat/+13", "fat/33", "fat/13/"] {
            assert!(composition(key).is_none());
        }
    }

    #[test]
    fn state_table_integrity() {
        assert!(!keys().is_empty());
        for (key, e) in table() {
            if key.starts_with("fat/") {
                assert_eq!(e.meshes, PRESET_IDS);
            }
            assert!(key.split_once('/').is_some());
            assert!(e.sha256.len() == 64 && e.sha256.bytes().all(|v| v.is_ascii_hexdigit()));
            assert!(e.bytes >= 1_433_542 * 12 && e.bytes <= (6_730_790 + 1_433_542) * 12);
            assert!(e.meshes.iter().all(|&i| i < 2164));
            assert!(e.meshes.windows(2).all(|w| w[0] < w[1]));
        }
    }

    #[test]
    fn detached_payload_is_atomic_and_valid_state_is_single_use() {
        let mut body = Assembly {
            skin_attributes: None,
            sparse_tissues: false,
            meshes: vec![crate::Mesh {
                normals: vec![],
                original_vertices: 3,
                original_triangles: 1,
                original_slots: 1,
                name: SKIN.into(),
                layer: "Skin".into(),
                vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 0., 1.]],
                triangles: vec![[0, 1, 2]],
                polygon_indices: vec![0],
                material_slots: vec![0],
                materials: vec![Some("skin".into())],
            }],
            hair: vec![crate::Hair {
                name: "guide".into(),
                points: 2,
                positions: vec![[0., 0., 0.], [0., 0.01, 0.]],
                radii: vec![0.0001; 2],
                anchors: vec![[0, 1, 2]],
                weights: vec![[1., 0., 0.]],
            }],
            state_key: None,
            retessellated: Vec::new(),
            quality_applied: false,
            tissue_attributes: None,
            render_tissue_attributes: None,
        };
        let make = |root: f32| {
            let bytes: Vec<_> = [
                0., 1., 0., 1., 1., 0., 0., 1., 1., 0., root, 0., 0., 1.01, 0.,
            ]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
            (
                Entry {
                    meshes: vec![0],
                    bytes: bytes.len(),
                    sha256: format!("{:x}", Sha256::digest(&bytes)),
                },
                bytes,
            )
        };
        let (bad, payload) = make(0.99);
        assert!(
            replace(&mut body, "test", &bad, &payload)
                .unwrap_err()
                .contains("root tolerance")
        );
        assert_eq!(body.meshes[0].vertices[0], [0.; 3]);
        assert_eq!(body.hair[0].positions[0], [0.; 3]);
        let (good, payload) = make(1.);
        assert!(replace(&mut body, "test", &bad, &payload).is_err());
        replace(&mut body, "test", &good, &payload).unwrap();
        assert_eq!(body.hair[0].positions[0], [0., 1., 0.]);
        assert!(replace(&mut body, "test", &good, &payload).is_err());
    }
}
