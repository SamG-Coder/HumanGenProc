//! Regenerate Blender's shading from the original polygons, with sparse
//! replacements only where a component crosses a signed-byte boundary.
use super::polygon_normals;
use glam::Vec3;
use human_assembly::{Assembly, Mesh};
use human_procedural::scalp::Scalp;

#[cfg(not(target_arch = "wasm32"))]
mod compiler;

// In the same order as the four meshes in each composition stream.
const MESHES: [usize; 4] = [57, 1000, 1001, 1652];
const POINTS: [usize; 4] = [266_198, 3_276, 3_276, 134_709];
pub(crate) type Corrections = [Vec<u32>; 4];

fn check_codes(codes: &[u32], len: usize) -> Result<(), String> {
    if codes.last().is_some_and(|&v| (v >> 8) as usize >= len)
        || codes.windows(2).any(|p| p[0] >> 8 >= p[1] >> 8)
    {
        return Err("Invalid or unordered surface correction".into());
    }
    Ok(())
}

pub(super) fn validate(sets: &[Corrections]) -> Result<(), String> {
    if sets.len() != 21 {
        return Err("Missing composition normals".into());
    }
    for set in sets {
        for (codes, points) in set.iter().zip(POINTS) {
            check_codes(codes, 3 * points)?;
        }
    }
    Ok(())
}

// A component address occupies the upper 24 bits. The low byte is the
// reference value. Restoring it before material splitting prevents seams.
pub(super) fn smooth(mesh: &Mesh, codes: &[u32]) -> Result<Vec<Vec3>, String> {
    let mut result = polygon_normals::smooth(mesh)?;
    apply(&mut result, codes, false)?;
    Ok(result)
}

pub(super) fn apply(result: &mut [Vec3], codes: &[u32], projected: bool) -> Result<(), String> {
    check_codes(codes, result.len() * 3)?;
    for &code in codes {
        let i = (code >> 8) as usize;
        let v = &mut result[i / 3][i % 3];
        // Keep rounding corrections on the original surface. A large
        // change on a projected face needs its new geometric normal.
        if !projected || (super::pack_component(*v) as i8).abs_diff(code as i8) <= 1 {
            *v = (code as i8) as f32 / 127.;
        }
    }
    Ok(())
}

pub struct SurfaceFields {
    fixed: Vec<Vec<u32>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) editable: Vec<Corrections>,
    limbus: Vec<u8>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) scalp: Option<Scalp>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) frames: Vec<[[f32; 4]; 4]>,
    #[cfg(not(target_arch = "wasm32"))]
    cages: Vec<Vec<[f32; 3]>>,
}

#[derive(Default)]
pub(super) struct Inputs<'a> {
    pub fitted: Option<Vec<[f32; 3]>>,
    pub codes: Option<&'a [u32]>,
    #[cfg(not(target_arch = "wasm32"))]
    pub frame: Option<u16>,
    #[cfg(not(target_arch = "wasm32"))]
    pub cage: Option<&'a [[f32; 3]]>,
    pub opacity: Option<&'a [u8]>,
}

#[derive(Default, Clone, Copy)]
pub(super) struct Shading<'a> {
    pub jaw: Option<&'a super::detail::Weights>,
    pub detail: Option<&'a super::detail::SkinDetail>,
    pub scalp: Option<&'a Scalp>,
    pub contacts: &'a [super::contact::Contact],
    source: Option<&'a SurfaceFields>,
    edits: Option<&'a Corrections>,
}

impl<'a> Shading<'a> {
    pub fn with_jaw(mut self, jaw: &'a super::detail::Weights) -> Self {
        self.jaw = Some(jaw);
        self
    }
    pub fn with_display(mut self, display: &'a super::Display) -> Self {
        self.detail = display.detail.as_ref();
        self.jaw = Some(&display.jaw);
        self.contacts = &display.contacts;
        self.scalp = display.scalp.as_ref();
        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn for_bake(source: Option<&'a SurfaceFields>) -> Self {
        Self {
            source,
            detail: None,
            jaw: None,
            scalp: source.and_then(|s| s.scalp.as_ref()),
            contacts: &[],
            edits: source.and_then(|s| s.editable.first()),
        }
    }

    pub fn for_state(body: &Assembly, sets: &'a [Corrections]) -> Result<Self, String> {
        if sets.is_empty() {
            return Ok(Self::default());
        }
        let index = match body.state_key() {
            None => 0,
            Some(key) => {
                key.strip_prefix("fat/")
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|n| (13..=32).contains(n))
                    .ok_or("No surface normals for this pose")?
                    - 12
            }
        };
        let edits = sets.get(index).ok_or("Missing surface corrections")?;
        Ok(Self {
            source: None,
            detail: None,
            jaw: None,
            scalp: None,
            contacts: &[],
            edits: Some(edits),
        })
    }

    pub fn for_mesh(&self, id: usize, mesh: &Mesh) -> Result<Inputs<'a>, String> {
        if let Some(edits) = self.edits
            && let Some(i) = MESHES.iter().position(|&m| m == id)
        {
            if mesh.vertices.len() != POINTS[i] {
                return Err("Wrong surface for composition shading".into());
            }
            return Ok(Inputs {
                codes: Some(&edits[i]),
                ..Inputs::default()
            });
        }
        let Some(source) = self.source else {
            return Ok(Inputs::default());
        };
        let opacity = match mesh.name.as_str() {
            "Bulbar conjunctiva estimate.l" => Some(&source.limbus[..12_544]),
            "Bulbar conjunctiva estimate.r" => Some(&source.limbus[12_544..]),
            _ => None,
        };
        // The 457 render overrides already include evaluated smooth normals.
        let codes = if mesh.normals.is_empty() {
            Some(
                source
                    .fixed
                    .get(id)
                    .ok_or("Missing fixed normals")?
                    .as_slice(),
            )
        } else {
            None
        };
        if opacity.is_some_and(|o| o.len() != mesh.vertices.len()) {
            return Err(format!("Misaligned opacity on {}", mesh.name));
        }
        Ok(Inputs {
            codes,
            #[cfg(not(target_arch = "wasm32"))]
            fitted: source.registered_surface(mesh)?,
            #[cfg(target_arch = "wasm32")]
            fitted: None,
            opacity,
            #[cfg(not(target_arch = "wasm32"))]
            cage: source
                .cages
                .get(id)
                .map(Vec::as_slice)
                .filter(|_| !mesh.normals.is_empty()),
            #[cfg(not(target_arch = "wasm32"))]
            frame: source
                .frames
                .get(id)
                .map(|f| if f[3][0] == 0. { 0 } else { id as u16 }),
        })
    }
}

#[cfg(test)]
mod public_tests {
    use super::*;

    #[test]
    fn catches_duplicate_out_of_order_and_out_of_range_components() {
        assert!(check_codes(&[0, 257, 767], 3).is_ok());
        for bad in [[1, 2], [256, 255], [0, 768]] {
            assert!(check_codes(&bad, 3).is_err());
        }
        let mut sets = vec![Corrections::default(); 21];
        validate(&sets).unwrap();
        sets[20][2].push((3 * POINTS[2] as u32) << 8);
        assert!(validate(&sets).is_err());
        sets.pop();
        assert!(validate(&sets).is_err());
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
