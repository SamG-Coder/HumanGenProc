//! Composition always supplies the body shape. Only an explicit T02 request
//! needs the internal shell's contact stencil, normals, materials and buffers.
use super::{
    Corrections, Display, Shading, SurfacePass, bake, contact, layer_names, privacy_bounds,
    surfaces,
};
use crate::Renderer;
use human_assembly::{Assembly, states::Presets};

const ADIPOSE: u32 = 1 << 12;

#[derive(Clone, Copy)]
pub(super) struct Layer {
    pub enabled: bool,
    pub key: Option<&'static str>,
}

impl Display {
    pub(crate) fn bind_lazy(body: &Assembly, edits: Vec<Corrections>) -> Result<Self, String> {
        if !body
            .meshes
            .get(57)
            .is_some_and(|m| m.layer.starts_with("T02 "))
        {
            return Err("Missing editable adipose surface".into());
        }
        Ok(Self {
            edits,
            adipose: Some(Layer {
                enabled: false,
                key: body.state_key(),
            }),
            ..Self::default()
        })
    }
}

impl Renderer {
    /// Request the current T02 shell in the streaming viewer. The draw mask
    /// hides it immediately on deselection. Reuse its pages until the next
    /// composition edit, which discards them if the layer is still hidden.
    /// Eager renderers always maintain the complete editable layer set.
    pub fn set_adipose(&mut self, presets: &mut Presets, enabled: bool) -> Result<(), String> {
        let Some(layer) = self.display.adipose else {
            return Ok(());
        };
        self.require_ready()?;
        if enabled && !self.pages.iter().any(|p| p.bit == ADIPOSE) {
            presets.with_adipose(|body| {
                let names = layer_names(body);
                if body.state_key() != layer.key
                    || privacy_bounds(body)? != self.bounds
                    || body.tissue_attributes.is_none()
                    || !names.get(12).is_some_and(|name| name.starts_with("T02 "))
                {
                    return Err("Adipose surface does not match the current composition".into());
                }
                // The two contact stencils are topology-dependent and identical
                // across the 21 verified compositions. Project anew on each edit.
                let contacts = if self.display.contacts.is_empty() && !self.display.edits.is_empty()
                {
                    Some(contact::bind(body)?)
                } else {
                    None
                };
                let mut shading =
                    Shading::for_state(body, &self.display.edits)?.with_display(&self.display);
                if let Some(bound) = &contacts {
                    shading.contacts = bound;
                }
                let mut pages = Vec::new();
                surfaces(
                    body,
                    &names,
                    SurfacePass::Adipose,
                    shading,
                    &self.display.skin,
                    |bit, transparent, batch| {
                        pages.push(batch.upload(&self.device, bit, transparent));
                        Ok(())
                    },
                )?;
                if pages.is_empty() || pages.iter().any(|p| p.bit != ADIPOSE) {
                    return Err("Incomplete adipose layer".into());
                }
                if let Some(bound) = contacts {
                    self.display.contacts = bound;
                }
                self.pages.extend(pages);
                bake::order_pages(&mut self.pages);
                Ok(())
            })?;
        }
        self.display.adipose = Some(Layer { enabled, ..layer });
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{ALL, BakeManifest, Lod};
    use human_assembly::{
        editable,
        states::{self, Composition},
    };
    use std::{fs, path::Path};

    #[test]
    fn exterior_and_adipose_partition_editable_layers() {
        for (layer, exterior, adipose) in [
            ("T01   Cartilage", false, false),
            ("T02   Adipose", false, true),
            ("T09   Skin", true, false),
            ("T11   Lining", true, false),
        ] {
            assert!(SurfacePass::All.includes(layer));
            assert_eq!(SurfacePass::Editable.includes(layer), exterior || adipose);
            assert_eq!(SurfacePass::Exterior.includes(layer), exterior);
            assert_eq!(SurfacePass::Adipose.includes(layer), adipose);
        }
    }

    #[test]
    #[ignore = "requires the private raw fitted bake, compositions and wgpu"]
    fn reveal_matches_eager_pixels_and_preserves_the_current_fit() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let dir = std::env::var_os("HGP_BAKE_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| root.join("fitted-e-raw/bake"));
        let raw = fs::read_to_string(dir.join("full.json")).unwrap();
        let manifest = || BakeManifest::verified(&raw, Lod::Full).unwrap();
        let body =
            human_assembly::editable::load(fs::File::open(dir.join("edit.bin")).unwrap()).unwrap();
        let mut presets = Presets::from_editable(body).unwrap();
        let bytes = fs::read(root.join("fat/17.bin")).unwrap();
        let (initial, _) = presets.stage("fat/17", &bytes, &[]).unwrap();
        let mut lazy = pollster::block_on(Renderer::create(
            320,
            480,
            initial,
            Some(manifest()),
            true,
            None,
        ))
        .unwrap();
        let mut eager =
            pollster::block_on(Renderer::native_baked(320, 480, initial, manifest())).unwrap();
        presets.commit_surfaces();
        lazy.enable_lazy().unwrap();
        eager.enable_lazy().unwrap();
        assert!(lazy.display.contacts.is_empty());
        let bytes = eager.geometry_bytes() - lazy.geometry_bytes();
        assert!(bytes > 0);
        println!("Deferred T02 GPU geometry: {bytes} bytes");

        let draw = |renderer: &mut Renderer, mask| {
            renderer.draw(0.32, 0.15, 1., mask).unwrap();
            renderer.read_rgba().unwrap()
        };
        let mut previous = Vec::new();
        for (key, visible) in [
            (None, false),
            (Some("fat/32"), false),
            (Some(""), true),
            (Some("fat/13"), false),
        ] {
            if let Some(key) = key {
                lazy.set_adipose(&mut presets, visible).unwrap();
                let changes = if key.is_empty() {
                    Vec::new()
                } else {
                    fs::read(root.join(format!("{key}.bin"))).unwrap()
                };
                let (patch, _) = presets.stage(key, &changes, &[]).unwrap();
                eager.replace_preset(patch).unwrap();
                lazy.replace_preset(patch).unwrap();
                presets.commit_surfaces();
            }
            assert_eq!(lazy.pages.iter().any(|p| p.bit == ADIPOSE), visible);
            assert_eq!(lazy.bounds, eager.bounds);
            let exterior = draw(&mut lazy, ALL & !ADIPOSE);
            assert!(exterior == draw(&mut eager, ALL & !ADIPOSE));
            assert!(exterior != previous);
            previous = exterior;
            let fitted: Vec<_> = lazy.pages.iter().map(|p| p.vertex.clone()).collect();
            lazy.set_adipose(&mut presets, true).unwrap();
            assert!(
                fitted
                    .iter()
                    .all(|buffer| lazy.pages.iter().any(|p| &p.vertex == buffer))
            );
            assert_eq!(lazy.geometry_bytes(), eager.geometry_bytes());
            for mask in [ADIPOSE, ALL] {
                assert!(draw(&mut lazy, mask) == draw(&mut eager, mask));
            }
            let page = lazy
                .pages
                .iter()
                .find(|p| p.bit == ADIPOSE)
                .unwrap()
                .vertex
                .clone();
            lazy.set_adipose(&mut presets, false).unwrap();
            lazy.set_adipose(&mut presets, true).unwrap();
            assert!(lazy.pages.iter().any(|p| p.vertex == page));
        }
    }

    #[test]
    #[ignore = "requires the private fitted bake, all composition captures and wgpu"]
    fn split_generated_compositions_match_the_four_surface_renderer() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let dir = std::env::var_os("HGP_BAKE_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| root.join("fitted-e-raw/bake"));
        let raw = fs::read_to_string(dir.join("full.json")).unwrap();
        let manifest = || BakeManifest::verified(&raw, Lod::Full).unwrap();
        let mut bytes = fs::read(dir.join("edit.bin")).unwrap();
        let mut original = Presets::from_editable(editable::load(&bytes[..]).unwrap()).unwrap();
        editable::encode_bare(&mut bytes).unwrap();
        let (mut exterior, shell) = editable::split_bare(&bytes).unwrap();
        let generated = |mut body: Assembly| {
            body.hair = human_procedural::groom::rest(&body.meshes[1652]).unwrap();
            Presets::from_editable(body).unwrap()
        };
        let mut full = generated(editable::decode_bare(&mut bytes).unwrap());
        drop(bytes);
        let mut split = generated(editable::decode_exterior(&mut exterior).unwrap());
        drop(exterior);
        let (rest, _) = full.stage("", &[], &[]).unwrap();
        let mut eager =
            pollster::block_on(Renderer::native_baked(320, 480, rest, manifest())).unwrap();
        let (skin, _) = split.stage("", &[], &[]).unwrap();
        assert!(editable::is_exterior(skin));
        let mut lazy = pollster::block_on(Renderer::create(
            320,
            480,
            skin,
            Some(manifest()),
            true,
            None,
        ))
        .unwrap();
        split.commit_surfaces();
        eager.enable_lazy().unwrap();
        lazy.enable_lazy().unwrap();
        assert!(!split.adipose_rest_ready());
        assert!(lazy.set_adipose(&mut split, true).is_err());
        let match_view = |lazy: &mut Renderer, eager: &mut Renderer, mask| {
            for gpu in [&mut *lazy, &mut *eager] {
                gpu.draw(0.32, 0.15, 1., mask).unwrap();
            }
            assert!(
                lazy.read_rgba().unwrap() == eager.read_rgba().unwrap(),
                "mask {mask:#x}"
            );
        };
        match_view(&mut lazy, &mut eager, ALL & !ADIPOSE);
        let mut rest = Some(shell);
        // First reveal happens after an edit. Further hidden edits keep the
        // template and samples, but no T02 positions from the old preset.
        for percent in (13..=32).chain([12]) {
            lazy.set_adipose(&mut split, false).unwrap();
            let (key, all, visible, delta) = if percent == 12 {
                (
                    String::new(),
                    Composition::Captured(vec![]),
                    Composition::Captured(vec![]),
                    vec![],
                )
            } else {
                let key = format!("fat/{percent}");
                let mut input = fs::read(root.join(format!("{key}.bin"))).unwrap();
                if percent == 13 {
                    // A full capture needs the topology first. Staging one
                    // must not install T02 positions on the empty shell.
                    assert!(split.stage(&key, &input, &[]).is_err());
                }
                original.encode_recipe(&key, &mut input).unwrap();
                input.truncate(states::SURFACE_RECIPE_BYTES);
                let (outside, inside) = states::split_surface_recipe(&input).unwrap();
                let (visible, delta) = (Composition::Exterior(outside.to_vec()), inside.to_vec());
                (key, Composition::Surface(input), visible, delta)
            };
            let (patch, _) = full.stage_composition(&key, all, &[]).unwrap();
            eager.replace_preset(patch).unwrap();
            let (patch, _) = split.stage_composition(&key, visible, &[]).unwrap();
            if percent != 12 {
                assert!(patch.meshes[57].vertices.is_empty());
            }
            lazy.replace_preset(patch).unwrap();
            split.commit_surfaces();
            assert!(!lazy.pages.iter().any(|page| page.bit == ADIPOSE));
            assert_eq!(lazy.bounds, eager.bounds);
            match_view(&mut lazy, &mut eager, ALL & !ADIPOSE);
            if percent == 13 {
                let mut damaged = delta.clone();
                damaged[0] ^= 1;
                assert!(split.restore_adipose(&key, rest.take(), damaged).is_err());
                assert!(split.adipose_rest_ready());
                assert!(!split.adipose_ready());
                assert!(lazy.set_adipose(&mut split, true).is_err());
                match_view(&mut lazy, &mut eager, ALL & !ADIPOSE);
            }
            if percent != 12 {
                assert!(!split.adipose_ready());
                split.restore_adipose(&key, None, delta).unwrap();
            }
            assert!(split.adipose_ready());
            lazy.set_adipose(&mut split, true).unwrap();
            assert_eq!(lazy.geometry_bytes(), eager.geometry_bytes());
            for mask in [ADIPOSE, ALL] {
                match_view(&mut lazy, &mut eager, mask);
            }
        }
    }
}
