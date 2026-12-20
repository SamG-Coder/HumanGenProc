//! Browser bridge for the complete protected assembly. Only counts leave the renderer.
use human_assembly::{load_reader, quality, states};
use human_body_render::{Renderer, layer_names};
use js_sys::Uint8Array;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::{self, Read};
use wasm_bindgen::prelude::*;

// Stream into the importer's bounded scratch space. Passing &[u8] through
// wasm-bindgen would first duplicate the entire 351 MiB pack in WASM memory.
struct Input {
    bytes: Uint8Array,
    offset: u32,
}

impl Read for Input {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let count = (self.bytes.length() - self.offset).min(out.len() as u32);
        let end = self.offset + count;
        self.bytes
            .subarray(self.offset, end)
            .copy_to(&mut out[..count as usize]);
        self.offset = end;
        Ok(count as usize)
    }
}

fn tissue(bytes: Uint8Array, size: u32, digest: &str) -> Result<Option<Vec<u8>>, String> {
    if bytes.length() == 0 {
        return Ok(None);
    }
    if bytes.length() != size {
        return Err("Incorrect tissue data size".into());
    }
    let data = bytes.to_vec();
    if format!("{:x}", Sha256::digest(&data)) != digest {
        return Err("Unexpected tissue attribute digest".into());
    }
    Ok(Some(data))
}

#[wasm_bindgen]
pub struct Body {
    renderer: Renderer,
    inventory: String,
}

#[wasm_bindgen]
impl Body {
    pub fn keys() -> String {
        json!(states::keys()).to_string()
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn open(
        canvas: web_sys::HtmlCanvasElement,
        manifest: String,
        bytes: Uint8Array,
        key: String,
        changes: Uint8Array,
        render_manifest: String,
        render: Uint8Array,
        pose: Uint8Array,
        skin: Uint8Array,
        tissues: Uint8Array,
        high_tissues: Uint8Array,
    ) -> Result<Body, String> {
        if bytes.length() != 368_354_628
            || changes.length() > 128 * 1024 * 1024
            || (key.is_empty() != (changes.length() == 0))
        {
            return Err("Unexpected assembly or state size".into());
        }
        let mut body = load_reader(&manifest, Input { bytes, offset: 0 })?;
        if !key.is_empty() {
            states::apply(&mut body, &key, &changes.to_vec())?;
        }
        let state = (!key.is_empty()).then_some(key.as_str());
        let upgraded = if !render_manifest.is_empty() {
            let input = Input {
                bytes: render,
                offset: 0,
            };
            if pose.length() != 0 {
                quality::apply_posed_reader(
                    &mut body,
                    &render_manifest,
                    input,
                    &key,
                    Input {
                        bytes: pose,
                        offset: 0,
                    },
                )?
            } else {
                quality::apply_reader(&mut body, &render_manifest, input, state)?
            }
        } else {
            0
        };
        if skin.length() != 0 {
            if skin.length() != 5927196 {
                return Err("Incorrect skin attribute size".into());
            }
            body.skin_attributes = Some(skin.to_vec());
        }
        body.tissue_attributes = tissue(
            tissues,
            26_697_567,
            "d0c3dd8d427b64bf04f49d191613ddcc96af7899384ecea8e9a6b45d3b3bd934",
        )?;
        if upgraded == quality::SURFACES {
            body.render_tissue_attributes = tissue(
                high_tissues,
                38_444_223,
                "c8e8cfd7aac7175a003be6af0901d17e122223b62e8ef135990abc67a1748d3d",
            )?;
        }
        let layers: Vec<_> = layer_names(&body)
            .iter()
            .map(|name| {
                let group = body.meshes.iter().filter(|mesh| &mesh.layer == name);
                json!({"name":name, "meshes":group.clone().count(),
                "vertices":group.clone().map(|m|m.vertices.len()).sum::<usize>(),
                "triangles":group.map(|m|m.triangles.len()).sum::<usize>()})
            })
            .collect();
        let renderer = Renderer::web(canvas, &body).await?;
        let inventory = json!({
            "layers":layers, "regions":body.hair.len(),
            "strands":body.hair.iter().map(|h|h.anchors.len()).sum::<usize>(),
            "points":body.hair.iter().map(|h|h.positions.len()).sum::<usize>(),
            "geometryBytes":renderer.geometry_bytes(),"upgraded":upgraded,
            "sampledSkin":body.skin_attributes.is_some(),
            "sampledTissues":body.tissue_attributes.is_some() && body.render_tissue_attributes.is_some()
        })
        .to_string();
        Ok(Self {
            renderer,
            inventory,
        })
    }

    pub fn inventory(&self) -> String {
        self.inventory.clone()
    }

    pub fn draw(
        &mut self,
        yaw: f32,
        pitch: f32,
        zoom: f32,
        mask: u32,
        focus_y: Option<f32>,
    ) -> Result<(), String> {
        self.renderer
            .draw_at(yaw, pitch, zoom, mask, focus_y.unwrap_or(0.865))
    }
}
