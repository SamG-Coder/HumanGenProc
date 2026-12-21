//! Keep only follicles and the current haircut. Each composition has a
//! fresh scalp, so changing weight cannot keep a previous fit by accident.
use super::{Batch, Display, HAIR, Page, head_hair};
use human_assembly::Assembly;

pub(crate) struct Haircut {
    scalp: Option<head_hair::Scalp>,
    active: (u8, u32, u8),
    page: Option<Page>,
    strands: usize,
}

#[cfg(target_arch = "wasm32")]
pub(crate) struct SavedCut((u8, u32, u8), Option<Page>, usize);

impl Haircut {
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn snapshot(&self) -> SavedCut {
        SavedCut(self.active, self.page.clone(), self.strands)
    }
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn restore(&mut self, saved: SavedCut) {
        SavedCut(self.active, self.page, self.strands) = saved;
    }

    pub(crate) fn bind(body: &Assembly, display: &Display) -> Result<Self, String> {
        let scalp = body
            .meshes
            .iter()
            .find(|m| m.layer.starts_with("T09 ") && !m.vertices.is_empty())
            .map(|skin| head_hair::extract(skin, display.scalp.as_ref()))
            .transpose()?;
        Ok(Self {
            scalp,
            active: (0, 0, 0),
            page: None,
            strands: 0,
        })
    }

    pub(crate) fn page(&self) -> Option<&Page> {
        self.page.as_ref()
    }
}

impl crate::Renderer {
    /// Returns the number of scalp strands separate from the original groom.
    pub fn haircut(&mut self, cut: u8, seed: u32) -> Result<usize, String> {
        self.haircut_profile(cut, seed, 0)
    }

    pub fn haircut_profile(&mut self, cut: u8, seed: u32, profile: u8) -> Result<usize, String> {
        if profile > 6 {
            return Err("Unknown scalp profile".into());
        }
        let state = &mut self.haircut;
        if state.active != (cut, seed, profile) {
            let mut batch = Batch::default();
            if cut != 0 {
                let scalp = state.scalp.as_ref().ok_or("Missing scalp reference")?;
                if self.portrait == crate::PortraitPass::Viewport {
                    head_hair::build(&mut batch, scalp, cut, seed, profile)?;
                } else {
                    head_hair::build_sampled(&mut batch, scalp, cut, seed, profile, true)?;
                }
            }
            state.strands = batch.vertices.len() / 2 - batch.indices.len() / 6;
            state.page =
                (!batch.indices.is_empty()).then(|| batch.upload(&self.device, HAIR, false));
            state.active = (cut, seed, profile);
        }
        Ok(state.strands)
    }
}
