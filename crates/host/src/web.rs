use human_model::{Patch, Session};
use human_render::Renderer;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Studio {
    renderer: Renderer,
    original: Patch,
    session: Session,
    dirty: bool,
    showing_original: bool,
}

#[wasm_bindgen]
impl Studio {
    pub async fn open(canvas: web_sys::HtmlCanvasElement, raw: String) -> Result<Studio, String> {
        let original = super::load_patch(&raw)?;
        let session = Session::new(original.clone())?;
        let renderer = Renderer::web(canvas, &original).await?;
        Ok(Self {
            renderer,
            original,
            session,
            dirty: false,
            showing_original: false,
        })
    }

    pub fn dispatch(&mut self, tool: &str, input: &str, approved: bool) -> Result<String, String> {
        if input.len() > 8192 {
            return Err("Command exceeds 8 KiB".into());
        }
        let payload = serde_json::from_str(input).map_err(|err| err.to_string())?;
        let response = self.session.dispatch(tool, payload, approved);
        self.dirty |= tool != "human_inspect" && response["ok"] == true;
        Ok(response.to_string())
    }

    pub fn draw(&mut self, yaw: f32, pitch: f32, zoom: f32, original: bool) -> Result<(), String> {
        if !self.dirty && original == self.showing_original {
            return self.renderer.redraw(yaw, pitch, zoom);
        }
        let patch = if original {
            &self.original
        } else {
            self.session.visible()
        };
        self.renderer.draw(patch, yaw, pitch, zoom)?;
        self.dirty = false;
        self.showing_original = original;
        Ok(())
    }

    // Local comparison builds only. No public geometry readback through the agent API.
    #[cfg(feature = "audit")]
    pub fn audit_sample(&self) -> String {
        serde_json::json!({
            "patch": self.session.visible(),
            "uploads": self.renderer.upload_bytes()
        })
        .to_string()
    }
}
