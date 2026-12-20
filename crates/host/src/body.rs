//! Browser bridge for the complete protected assembly. Only counts leave the renderer.
use human_assembly::{load_reader, states};
use human_body_render::{Renderer, layer_names};
use js_sys::Uint8Array;
use serde_json::json;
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

    pub async fn open(
        canvas: web_sys::HtmlCanvasElement,
        manifest: String,
        bytes: Uint8Array,
        key: String,
        changes: Uint8Array,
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
            "geometryBytes":renderer.geometry_bytes()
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
