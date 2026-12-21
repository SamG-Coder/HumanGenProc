//! A detached WebGPU surface shares the main device and immutable geometry.
//! Only the small render targets persist between preview frames.
use super::{PortraitPass, Pose, Renderer, Targets, gpu};
use std::mem::swap;
use web_sys::HtmlCanvasElement;

pub(super) struct Thumbnail {
    canvas: HtmlCanvasElement,
    surface: gpu::Surface<'static>,
    targets: Targets,
    config: gpu::SurfaceConfiguration,
    cached_view: Option<(u32, u32)>,
    width: u32,
    height: u32,
}

impl Thumbnail {
    fn new(renderer: &Renderer, canvas: HtmlCanvasElement) -> Result<Self, String> {
        let width = canvas.width();
        let height = canvas.height();
        super::dimensions(width, height)?;
        let surface = renderer
            .instance
            .create_surface(gpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|e| e.to_string())?;
        let config = gpu::SurfaceConfiguration {
            width,
            height,
            ..renderer.config.clone()
        };
        surface.configure(&renderer.device, &config);
        let targets = Targets::new(&renderer.device, width, height, renderer.format);
        Ok(Self {
            canvas,
            surface,
            targets,
            config,
            cached_view: None,
            width,
            height,
        })
    }

    fn exchange(&mut self, r: &mut Renderer) {
        swap(&mut self.canvas, &mut r.canvas);
        swap(&mut self.surface, &mut r.surface);
        swap(&mut self.config, &mut r.config);
        swap(&mut self.targets, &mut r.targets);
        swap(&mut self.width, &mut r.width);
        swap(&mut self.height, &mut r.height);
    }
}

impl Renderer {
    pub fn release_thumbnail(&mut self) {
        self.thumbnail = None;
    }

    /// Stage one style on shared buffers, restoring the live handles even when
    /// grooming or drawing fails. No editor state is committed by this call.
    pub fn thumbnail(
        &mut self,
        canvas: HtmlCanvasElement,
        view_key: (u32, u32),
        cut: Option<(u8, u32, u8)>,
        draw: impl FnOnce(&mut Renderer) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut target = match self.thumbnail.take() {
            Some(t) if t.canvas == canvas => t,
            _ => Thumbnail::new(self, canvas)?,
        };
        let pose = self.pose;
        let pages = cut.is_none().then(|| self.pages.clone());
        let active = self.haircut.snapshot();
        target.exchange(self);
        self.pose = Pose::Rest;
        // Only fibres change within one revision at a fixed zoom. The fibre
        // pass tests depth without writing it, so both face targets survive.
        self.portrait = if target.cached_view == Some(view_key) {
            PortraitPass::CachedHead
        } else {
            PortraitPass::Head
        };
        let result = (|| {
            if let Some((style, seed, profile)) = cut {
                self.haircut_profile(style, seed, profile)?;
            }
            draw(self)
        })();
        self.portrait = PortraitPass::Viewport;
        target.cached_view = result.is_ok().then_some(view_key);
        self.haircut.restore(active);
        if let Some(old) = pages {
            self.pages = old;
        }
        self.pose = pose;
        target.exchange(self);
        self.thumbnail = Some(target);
        result
    }
}
