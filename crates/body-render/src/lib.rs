//! Full pinned rest assembly. The isolated locomotor layers use their own
//! unoccluded anatomy view. Body and other tissue views retain coverage.
mod appearance;
#[cfg(all(feature = "native-exterior", not(target_arch = "wasm32")))]
mod exterior;
mod focus;
pub use focus::Focus;
pub mod jaw;
pub mod leg_depth;
pub mod motion;
mod pages;
mod recorded;
#[cfg(target_arch = "wasm32")]
mod thumbnail;
pub use appearance::{Appearance, Pose};
use glam::Vec3;
use gpu::{BufferUsages as Usage, TextureFormat as Format};
use human_assembly::Assembly;
pub use pages::detail::SkinDetail;
pub use pages::{
    ALL, HAIR,
    bake::{BakeManifest, PreparedBake},
    layer_names,
};
#[cfg(not(target_arch = "wasm32"))]
pub use pages::{
    bake::{bake_static, bake_with_fields},
    fields::SurfaceFields,
};
use wgpu as gpu;

const STUDIO_SHADER: &str = concat!(
    include_str!("body.wgsl"),
    "\n",
    include_str!("portrait.wgsl"),
    "\n",
    include_str!("jaw.wgsl"),
    "\n",
    include_str!("motion.wgsl"),
    "\n",
    include_str!("recorded.wgsl"),
    "\n",
    include_str!("recorded/fabric.wgsl"),
    "\n",
    include_str!("knit.wgsl"),
    "\n",
    include_str!("colour.wgsl"),
);

const DEPTH: Format = Format::Depth32Float;
const LINEAR: Format = Format::Rgba16Float;
const SAMPLES: u32 = 4;

const SKELETAL: u32 = ((1 << 11) - 1) | (3 << 23);

pub const fn bones_only(mask: u32) -> bool {
    mask != 0 && mask & !SKELETAL == 0
}

/// The same positive allowlist as the Bones & muscles preset. T01, T03
/// and T04 use the walk's skeletal field. Other tissues, including T02,
/// require the full surface pass. An empty selection is never an isolation.
pub const fn locomotor_only(mask: u32) -> bool {
    const SUPPORT: u32 = (1 << 11) | (1 << 13) | (1 << 14);
    mask != 0 && mask & !(SKELETAL | SUPPORT) == 0
}

/// Geometry source for a verified assembly. Both choices retain every hair guide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lod {
    #[default]
    Full,
    Viewport,
}

impl Lod {
    // The private manifests pin one topology per source across all captured poses.
    fn topology(self) -> (usize, usize, usize) {
        match self {
            Self::Full => (12_471_853, 24_886_457, human_assembly::quality::SURFACES),
            Self::Viewport => (6_730_790, 13_408_377, 0),
        }
    }

    fn validate_topology(self, body: &Assembly) -> Result<(), String> {
        let mut counts = (0, 0, 0);
        for mesh in &body.meshes {
            counts.0 += mesh.vertices.len();
            counts.1 += mesh.triangles.len();
            counts.2 += usize::from(mesh.vertices.len() != mesh.original_vertices);
        }
        if counts != self.topology() {
            return Err(format!(
                "Expected {self:?} topology {:?}, received {counts:?}",
                self.topology()
            ));
        }
        Ok(())
    }

    fn validate(self, body: &Assembly) -> Result<(), String> {
        self.validate_topology(body)?;
        if body.skin_attributes.is_none()
            || body.tissue_attributes.is_none()
            || (self == Self::Full && body.render_tissue_attributes.is_none())
        {
            return Err(format!("Missing sampled materials for {self:?}"));
        }
        Ok(())
    }
}

struct Targets {
    color: gpu::TextureView,
    resolved: gpu::TextureView,
    groom: gpu::TextureView,
    depth: gpu::TextureView,
    #[cfg(not(target_arch = "wasm32"))]
    output: gpu::Texture,
}

fn size(width: u32, height: u32) -> gpu::Extent3d {
    gpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

fn dimensions(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 || width > 8192 || height > 8192 || width * height > 9_000_000 {
        return Err("Invalid M1 viewport dimensions".into());
    }
    Ok(())
}

impl Targets {
    fn new(device: &gpu::Device, w: u32, h: u32, _format: Format) -> Self {
        let make = |format, sample_count, usage| {
            device.create_texture(&gpu::TextureDescriptor {
                label: Some("body viewport"),
                size: size(w, h),
                mip_level_count: 1,
                sample_count,
                dimension: gpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let render = gpu::TextureUsages::RENDER_ATTACHMENT;
        Self {
            color: make(LINEAR, SAMPLES, render).create_view(&Default::default()),
            resolved: make(LINEAR, 1, render | gpu::TextureUsages::TEXTURE_BINDING)
                .create_view(&Default::default()),
            groom: make(LINEAR, 1, render | gpu::TextureUsages::TEXTURE_BINDING)
                .create_view(&Default::default()),
            depth: make(DEPTH, SAMPLES, render | gpu::TextureUsages::TEXTURE_BINDING)
                .create_view(&Default::default()),
            #[cfg(not(target_arch = "wasm32"))]
            output: make(_format, 1, render | gpu::TextureUsages::COPY_SRC),
        }
    }
}

// A ribbon wider than the projected strand represents fractional coverage.
// It must pass the opaque depth test without occluding later ribbons or
// depositing the expanded silhouette in the screen-space shadow map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DrawLayer {
    Solid,
    Optical,
    Fibre,
}

impl DrawLayer {
    fn for_page(bit: u32, transparent: bool) -> Self {
        if bit == HAIR {
            Self::Fibre
        } else if transparent {
            Self::Optical
        } else {
            Self::Solid
        }
    }

    fn writes_depth(self) -> bool {
        self != Self::Fibre
    }
}

struct Pipeline {
    pipeline: gpu::RenderPipeline,
    group: gpu::BindGroup,
}

#[derive(Clone, Copy, PartialEq)]
enum PortraitPass {
    Viewport,
    #[cfg(target_arch = "wasm32")]
    Head,
    CachedHead,
}

pub struct Renderer {
    portrait: PortraitPass,
    jaw: jaw::Jaw,
    #[cfg(target_arch = "wasm32")]
    instance: gpu::Instance,
    #[cfg(target_arch = "wasm32")]
    thumbnail: Option<thumbnail::Thumbnail>,
    device: gpu::Device,
    queue: gpu::Queue,
    surfaces: Pipeline,
    transparent: Pipeline,
    fibres: Pipeline,
    finish: gpu::RenderPipeline,
    bounds: [[f32; 3]; 2],
    pages: Vec<pages::Page>,
    loading: Option<pages::bake::Stream>,
    display: pages::Display,
    camera: gpu::Buffer,
    appearance: Appearance,
    pose: Pose,
    pub thigh_registration: bool,
    recorded: recorded::Walk,
    haircut: pages::haircut::Haircut,
    optics: Vec<pages::Page>,
    targets: Targets,
    format: Format,
    width: u32,
    height: u32,
    #[cfg(target_arch = "wasm32")]
    canvas: web_sys::HtmlCanvasElement,
    #[cfg(target_arch = "wasm32")]
    surface: gpu::Surface<'static>,
    #[cfg(target_arch = "wasm32")]
    config: gpu::SurfaceConfiguration,
}

impl Renderer {
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn native(width: u32, height: u32, body: &Assembly) -> Result<Self, String> {
        Self::create(width, height, body, None, false, None).await
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn web(canvas: web_sys::HtmlCanvasElement, body: &Assembly) -> Result<Self, String> {
        Self::create(
            canvas.width(),
            canvas.height(),
            body,
            None,
            false,
            None,
            canvas,
        )
        .await
    }

    /// Check the caller's chosen geometry and material streams before upload.
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn native_with_lod(
        width: u32,
        height: u32,
        body: &Assembly,
        lod: Lod,
    ) -> Result<Self, String> {
        lod.validate(body)?;
        Self::native(width, height, body).await
    }

    /// Choose the assembly before uploading. Switching levels requires reloading it.
    #[cfg(target_arch = "wasm32")]
    pub async fn web_with_lod(
        canvas: web_sys::HtmlCanvasElement,
        body: &Assembly,
        lod: Lod,
    ) -> Result<Self, String> {
        lod.validate(body)?;
        Self::web(canvas, body).await
    }

    /// Upload only editable geometry. Static pages must be streamed and
    /// verified in full unless the caller explicitly enables lazy streaming.
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn native_baked(
        width: u32,
        height: u32,
        body: &Assembly,
        manifest: BakeManifest,
    ) -> Result<Self, String> {
        Self::create(width, height, body, Some(manifest), false, None).await
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn web_baked(
        canvas: web_sys::HtmlCanvasElement,
        body: &Assembly,
        manifest: BakeManifest,
    ) -> Result<Self, String> {
        Self::create(
            canvas.width(),
            canvas.height(),
            body,
            Some(manifest),
            false,
            None,
            canvas,
        )
        .await
    }

    /// Stream optional anatomy after the editable exterior is ready.
    #[cfg(target_arch = "wasm32")]
    pub async fn web_lazy(
        canvas: web_sys::HtmlCanvasElement,
        body: &Assembly,
        manifest: BakeManifest,
        detail: Option<SkinDetail>,
    ) -> Result<Self, String> {
        Self::create(
            canvas.width(),
            canvas.height(),
            body,
            Some(manifest),
            true,
            detail,
            canvas,
        )
        .await
    }

    async fn create(
        width: u32,
        height: u32,
        body: &Assembly,
        manifest: Option<BakeManifest>,
        lazy: bool,
        detail: Option<SkinDetail>,
        #[cfg(target_arch = "wasm32")] canvas: web_sys::HtmlCanvasElement,
    ) -> Result<Self, String> {
        dimensions(width, height)?;
        let mut manifest = manifest;
        let edits = manifest
            .as_mut()
            .map(BakeManifest::take_edits)
            .unwrap_or_default();
        let mut display = if lazy {
            pages::Display::bind_lazy(body, edits)?
        } else {
            pages::Display::bind(body, edits)?
        };
        display.bind_detail(body, detail)?;
        if let Some(m) = &manifest {
            display.scalp = m.scalp()?;
        }
        let loading = manifest
            .map(|m| {
                if lazy {
                    m.begin_lazy(body)
                } else {
                    m.begin(body)
                }
            })
            .transpose()?;

        let instance = gpu::Instance::new(gpu::InstanceDescriptor::new_without_display_handle());
        #[cfg(target_arch = "wasm32")]
        let surface = instance
            .create_surface(gpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|e| e.to_string())?;
        let adapter = instance
            .request_adapter(&gpu::RequestAdapterOptions {
                #[cfg(target_arch = "wasm32")]
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        let (device, queue) = adapter
            .request_device(&Default::default())
            .await
            .map_err(|e| e.to_string())?;
        #[cfg(target_arch = "wasm32")]
        let config = surface
            .get_default_config(&adapter, width, height)
            .ok_or("No WebGPU surface format")?;
        #[cfg(target_arch = "wasm32")]
        let format = {
            surface.configure(&device, &config);
            config.format
        };
        #[cfg(not(target_arch = "wasm32"))]
        let format = Format::Rgba8UnormSrgb;
        // Preserve the pixel-centre sampling of the original unbaked and
        // revision-1 paths for the frozen browser regression. Both the
        // calibrated reference and procedural builds use the same centroids.
        let source = STUDIO_SHADER;
        let shader = device.create_shader_module(gpu::ShaderModuleDescriptor {
            label: Some("Studio anatomy and fabric"),
            source: gpu::ShaderSource::Wgsl(if display.edits.is_empty() {
                source
                    .replace("@interpolate(perspective, centroid) ", "")
                    .into()
            } else {
                source.into()
            }),
        });
        let camera = device.create_buffer(&gpu::BufferDescriptor {
            label: Some("camera"),
            size: size_of::<appearance::Scene>() as u64,
            usage: Usage::UNIFORM | Usage::COPY_DST,
            mapped_at_creation: false,
        });
        let mut recorded = recorded::Walk::new(&device, &shader);
        recorded.set_state(body.state_key());
        let make = |layer: DrawLayer| -> Pipeline {
            let descriptor = gpu::RenderPipelineDescriptor {
                label: Some("body"),
                layout: None,
                vertex: gpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(gpu::VertexBufferLayout {
                        array_stride: 24,
                        step_mode: gpu::VertexStepMode::Vertex,
                        attributes: &gpu::vertex_attr_array![0=>Float32x3,1=>Snorm8x4,2=>Unorm8x4,3=>Unorm8x4],
                    })],
                },
                primitive: gpu::PrimitiveState {
                    topology: gpu::PrimitiveTopology::TriangleList,
                    ..Default::default()
                },
                depth_stencil: Some(gpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(layer.writes_depth()),
                    depth_compare: Some(gpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: gpu::MultisampleState {
                    count: SAMPLES,
                    ..Default::default()
                },
                fragment: Some(gpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(gpu::ColorTargetState {
                        format: LINEAR,
                        blend: (layer != DrawLayer::Solid)
                            .then_some(gpu::BlendState::ALPHA_BLENDING),
                        write_mask: gpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            };
            let pipeline = device.create_render_pipeline(&descriptor);
            let group = recorded::group(&device, &pipeline, &camera, &recorded);
            Pipeline { pipeline, group }
        };
        let surfaces = make(DrawLayer::Solid);
        let transparent = make(DrawLayer::Optical);
        let fibres = make(DrawLayer::Fibre);
        let screen_pipeline = |entry, target: Format| {
            device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
                label: Some("Depth contact shading"),
                layout: None,
                vertex: gpu::VertexState {
                    module: &shader,
                    entry_point: Some("fullscreen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(gpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(target.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let finish = screen_pipeline("finish", format);
        let bounds = pages::privacy_bounds(body)?;
        let pages = if loading.is_some() {
            pages::build_pages(&device, body, Some(&[]), &display)?
        } else {
            pages::build_pages(&device, body, None, &display)?
        };
        let haircut = pages::haircut::Haircut::bind(body, &display)?;
        let targets = Targets::new(&device, width, height, format);
        Ok(Self {
            device,
            queue,
            surfaces,
            transparent,
            fibres,
            finish,
            bounds,
            pages,
            loading,
            display,
            camera,
            appearance: Appearance::default(),
            pose: Pose::Rest,
            thigh_registration: false,
            recorded,
            haircut,
            #[cfg(target_arch = "wasm32")]
            instance,
            #[cfg(target_arch = "wasm32")]
            thumbnail: None,
            portrait: PortraitPass::Viewport,
            jaw: jaw::Jaw::default(),
            optics: Vec::new(),
            targets,
            format,
            width,
            height,
            #[cfg(target_arch = "wasm32")]
            canvas,
            #[cfg(target_arch = "wasm32")]
            surface,
            #[cfg(target_arch = "wasm32")]
            config,
        })
    }

    /// Reuse the device, pipelines, surface and targets for a complete pose.
    /// Consuming self ensures a failed upload cannot present a partial body.
    pub fn with_pose(mut self, body: &Assembly, lod: Lod) -> Result<Self, String> {
        lod.validate(body)?;
        self.bounds = pages::privacy_bounds(body)?;
        self.loading = None;
        self.display = pages::Display::default();
        self.pages.clear();
        self.optics.clear();
        self.haircut = pages::haircut::Haircut::bind(body, &self.display)?;
        self.pose = Pose::Rest;
        self.pages = pages::build_pages(&self.device, body, None, &self.display)?;
        self.recorded.set_state(body.state_key());
        Ok(self)
    }

    pub fn geometry_bytes(&self) -> u64 {
        // Multiple material draws can refer to one baked allocation, and
        // repeated groom layouts share index buffers. Count each buffer once.
        let mut buffers: Vec<_> = self
            .pages
            .iter()
            .chain(&self.optics)
            .chain(self.haircut.page())
            .flat_map(|p| {
                [&p.vertex, &p.index]
                    .into_iter()
                    .chain(p.head_indices.as_ref())
            })
            .collect();
        buffers.sort_unstable();
        buffers.dedup();
        buffers.into_iter().map(gpu::Buffer::size).sum()
    }

    pub fn draw(&mut self, yaw: f32, pitch: f32, zoom: f32, mask: u32) -> Result<(), String> {
        self.draw_at(yaw, pitch, zoom, mask, 0.865)
    }

    /// Centre the orthographic orbit on a canonical height in metres.
    pub fn draw_at(
        &mut self,
        yaw: f32,
        pitch: f32,
        zoom: f32,
        mask: u32,
        focus_y: f32,
    ) -> Result<(), String> {
        self.draw_panned(yaw, pitch, zoom, mask, focus_y, [0.; 2])
    }

    /// Screen fractions measured right and down. Move the camera origin so
    /// depth reconstruction and the guard follow the same projection.
    pub fn draw_panned(
        &mut self,
        yaw: f32,
        pitch: f32,
        zoom: f32,
        mask: u32,
        focus_y: f32,
        pan: [f32; 2],
    ) -> Result<(), String> {
        self.draw_scaled(yaw, pitch, zoom, mask, focus_y, pan, 0., [0.; 4])
    }

    /// Apply longitudinal changes in metres after posing, with a world-space focus.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_scaled(
        &mut self,
        yaw: f32,
        pitch: f32,
        zoom: f32,
        mask: u32,
        focus_y: f32,
        pan: [f32; 2],
        delta: f32,
        composition: [f32; 4],
    ) -> Result<(), String> {
        self.draw_focused(
            yaw,
            pitch,
            zoom,
            mask,
            Focus::Height(focus_y),
            pan,
            delta,
            composition,
        )
    }

    /// Frame a posed landmark or use a fixed vertical origin in world space.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_focused(
        &mut self,
        yaw: f32,
        pitch: f32,
        zoom: f32,
        mask: u32,
        focus: Focus,
        pan: [f32; 2],
        delta: f32,
        composition: [f32; 4],
    ) -> Result<(), String> {
        self.require_ready()?;
        let target = self.focus_point(focus, delta);
        if !pan.iter().all(|v| (-100.0..=100.0).contains(v))
            || !yaw.is_finite()
            || !pitch.is_finite()
            || !(0.01..=100.).contains(&zoom)
            || !target.is_finite()
            || !(-0.1..=2.5).contains(&target.y)
            || !(-0.334..=0.267).contains(&delta)
            || composition.iter().any(|v| !v.is_finite())
        {
            return Err("Invalid camera".into());
        }
        #[cfg(target_arch = "wasm32")]
        let frame = {
            let (w, h) = (self.canvas.width(), self.canvas.height());
            if (w, h) != (self.width, self.height) {
                dimensions(w, h)?;
                self.width = w;
                self.height = h;
                self.config.width = w;
                self.config.height = h;
                self.surface.configure(&self.device, &self.config);
                self.targets = Targets::new(&self.device, w, h, self.format);
            }
            match self.surface.get_current_texture() {
                gpu::CurrentSurfaceTexture::Success(t)
                | gpu::CurrentSurfaceTexture::Suboptimal(t) => t,
                other => return Err(format!("Cannot acquire WebGPU surface: {other:?}")),
            }
        };
        #[cfg(target_arch = "wasm32")]
        let output = frame.texture.create_view(&Default::default());
        #[cfg(not(target_arch = "wasm32"))]
        let output = self.targets.output.create_view(&Default::default());
        let srgb = self.format.is_srgb();
        let mut camera = camera(
            yaw,
            pitch,
            zoom,
            self.width as f32 / self.height as f32,
            !srgb,
            target.y,
        );
        let right = Vec3::from_slice(&camera[0]);
        let up = Vec3::from_slice(&camera[1]);
        let shift = up * (2. * pan[1] / camera[1][3]) - right * (2. * pan[0] / camera[0][3]);
        let origin = target + shift;
        camera[3][..3].copy_from_slice(&origin.to_array());
        let captured = matches!(self.pose, Pose::Walk(_)) && self.has_walk();
        let mut scene = self.appearance.scene(
            if captured { Pose::Rest } else { self.pose },
            [
                camera[0],
                camera[1],
                camera[2],
                camera[3],
                [self.width as f32, self.height as f32, 0., 0.],
                Vec3::from(self.bounds[0]).extend(0.).to_array(),
                Vec3::from(self.bounds[1]).extend(0.).to_array(),
            ],
        );
        let fitted = self.thigh_registration;
        let moving_jaw = self.portrait == PortraitPass::Viewport && self.jaw != jaw::Jaw::default();
        let mask = if moving_jaw && mask & (1 << 19) != 0 && self.has_lip_binding() {
            mask | jaw::TEETH
        } else {
            mask
        };
        let margin = self
            .appearance
            .margin(self.pose)
            .max(if fitted { 0.022 } else { 0. })
            + if moving_jaw { 0.065 } else { 0. }
            + delta.abs()
            + if composition == [0.; 4] { 0. } else { 0.03 };
        scene[62] = human_life::height::offsets(delta);
        scene[63] = composition;
        scene[4][2] = u8::from(fitted) as f32;
        let isolated = locomotor_only(mask);
        if isolated {
            // Preserve the complete hip and upper thigh in anatomical views.
            scene[6] = [0.; 4];
        }
        if captured {
            scene[13] = [2., (self.recorded.composition - 12) as f32 / 20., 0., 0.];
        }
        if moving_jaw {
            scene[13][2] = 1.;
            scene[13][3] = u8::from(mask & (1 << 19) == 0) as f32;
            scene[71..73].copy_from_slice(&self.jaw.uniforms());
        }
        self.queue
            .write_buffer(&self.camera, 0, bytemuck::cast_slice(&scene[..]));

        let mut encoder = self.device.create_command_encoder(&Default::default());
        if captured && let Pose::Walk(time) = self.pose {
            if isolated {
                self.prepare_bones(time);
            } else {
                self.recorded.build_shape = composition;
                self.prepare_walk(time, &mut encoder);
            }
        }
        // Reuse the multisample attachment. Resolve the groom independently
        // so the contact filter never projects the skull onto foreground hair.
        let layers = [
            (&self.surfaces, DrawLayer::Solid),
            (&self.transparent, DrawLayer::Optical),
            (&self.fibres, DrawLayer::Fibre),
        ];
        for (target, group, depth_load) in [
            (&self.targets.resolved, &layers[..2], gpu::LoadOp::Clear(1.)),
            (&self.targets.groom, &layers[2..], gpu::LoadOp::Load),
        ] {
            if self.portrait == PortraitPass::CachedHead && group[0].1 == DrawLayer::Solid {
                continue;
            }
            let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("body preview"),
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view: &self.targets.color,
                    resolve_target: Some(target),
                    depth_slice: None,
                    ops: gpu::Operations {
                        load: gpu::LoadOp::Clear(gpu::Color::TRANSPARENT),
                        store: gpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth,
                    depth_ops: Some(gpu::Operations {
                        load: depth_load,
                        store: gpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            // Cover first. Draw surfaces and fibres only after the depth
            // buffer has the opaque guard. No independent toggle exists.
            for &(pipeline, layer) in group {
                pass.set_pipeline(&pipeline.pipeline);
                pass.set_bind_group(0, &pipeline.group, &[]);
                // The full neural layer already contains the exact same optical surfaces.
                let mut next_root = self
                    .display
                    .detail
                    .as_ref()
                    .map_or(0, |d| d.bindings().len() as u32);
                let eyes = self.optics.iter().rev().filter(|_| mask & (1 << 17) == 0);
                for page in self
                    .pages
                    .iter()
                    .rev()
                    .chain(eyes)
                    .chain(self.haircut.page())
                {
                    if (page.bit == 0 && isolated)
                        || DrawLayer::for_page(page.bit, page.transparent) != layer
                        || (page.bit != 0 && mask & page.bit == 0)
                    {
                        continue;
                    }
                    if self.portrait != PortraitPass::Viewport {
                        if page.bit == 0 || !page.head_visible {
                            continue;
                        }
                        if let Some(index) = &page.head_indices {
                            pass.set_vertex_buffer(0, page.vertex.slice(..));
                            pass.set_index_buffer(index.slice(..), gpu::IndexFormat::Uint32);
                            pass.draw_indexed(0..(index.size() / 4) as u32, 0, 0..1);
                            continue;
                        }
                    }
                    if let Some(slice) = &page.baked {
                        if !slice.visible_with_margin(&camera, margin) {
                            continue;
                        }
                        pass.set_vertex_buffer(0, page.vertex.slice(slice.start..slice.indices));
                        pass.set_index_buffer(
                            page.index.slice(slice.indices..slice.end),
                            page.index_format,
                        );
                    } else {
                        pass.set_vertex_buffer(0, page.vertex.slice(..));
                        pass.set_index_buffer(page.index.slice(..), page.index_format);
                    }
                    if moving_jaw && jaw::draw(&mut pass, page, captured) {
                        continue;
                    }
                    if captured && self.recorded.draw_bone_page(&mut pass, page) {
                        continue;
                    }
                    let id = if captured {
                        self.recorded
                            .muscles
                            .binding(page)
                            .unwrap_or_else(|| recorded::draw_id(page, &mut next_root))
                    } else {
                        0
                    };
                    // Identify T04 independently of the baked colour program.
                    // Recorded muscle pages already carry their own binding tag.
                    let id = if page.bit == 1 << 14 && id == 0 {
                        0x1000_0000
                    } else if moving_jaw && matches!(page.bit.trailing_zeros(), 16 | 18) {
                        // T06 mandibular nodes and T08 oral tissues remain
                        // separate from the contractile T04 muscle field.
                        id | 0x0200_0000
                    } else {
                        id
                    };
                    pass.draw_indexed(0..page.count, 0, id..id + 1);
                }
            }
        }
        {
            let group = self.device.create_bind_group(&gpu::BindGroupDescriptor {
                label: Some("Contact pass inputs"),
                layout: &self.finish.get_bind_group_layout(0),
                entries: &[
                    gpu::BindGroupEntry {
                        binding: 0,
                        resource: self.camera.as_entire_binding(),
                    },
                    gpu::BindGroupEntry {
                        binding: 1,
                        resource: gpu::BindingResource::TextureView(&self.targets.resolved),
                    },
                    gpu::BindGroupEntry {
                        binding: 10,
                        resource: gpu::BindingResource::TextureView(&self.targets.groom),
                    },
                    gpu::BindGroupEntry {
                        binding: 2,
                        resource: gpu::BindingResource::TextureView(&self.targets.depth),
                    },
                ],
            });
            let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Contact pass"),
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view: &output,
                    resolve_target: None,
                    depth_slice: None,
                    ops: gpu::Operations {
                        load: gpu::LoadOp::Clear(gpu::Color::BLACK),
                        store: gpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.finish);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        #[cfg(target_arch = "wasm32")]
        self.queue.present(frame);
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_rgba(&self) -> Result<Vec<u8>, String> {
        let row = self.width * 4;
        let stride = row.next_multiple_of(gpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let bytes = self.device.create_buffer(&gpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(stride) * u64::from(self.height),
            usage: Usage::COPY_DST | Usage::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.targets.output.as_image_copy(),
            gpu::TexelCopyBufferInfo {
                buffer: &bytes,
                layout: gpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            size(self.width, self.height),
        );
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        bytes
            .slice(..)
            .map_async(gpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        self.device
            .poll(gpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let mapped = bytes
            .slice(..)
            .get_mapped_range()
            .map_err(|e| e.to_string())?;
        Ok(mapped
            .chunks_exact(stride as usize)
            .flat_map(|r| r[..row as usize].iter().copied())
            .collect())
    }
}

fn camera(
    yaw: f32,
    pitch: f32,
    zoom: f32,
    aspect: f32,
    encode: bool,
    focus_y: f32,
) -> [[f32; 4]; 4] {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let eye = Vec3::new(sy * cp, sp, cy * cp);
    let right = Vec3::new(cy, 0., -sy);
    let up = eye.cross(right);
    let scale = zoom * 0.99 * (aspect / 0.54).min(1.);
    [
        right.extend(scale / aspect).to_array(),
        up.extend(scale).to_array(),
        eye.extend(0.21).to_array(),
        [0., focus_y, 0., if encode { 1. } else { 0. }],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    fn assert_cloth(p: &[u8]) {
        assert!(
            p[3] == 255 && p[0] > 5 && p[0] < 110 && p[2] > p[0],
            "Expected opaque charcoal cloth, got {p:?}"
        );
    }

    #[test]
    fn lod_default_and_subdivision_delta() {
        assert_eq!(Lod::default(), Lod::Full);
        let (v, t, upgrades) = Lod::Full.topology();
        let (base_v, base_t, base_upgrades) = Lod::Viewport.topology();
        assert_eq!(
            (v - base_v, t - base_t, upgrades - base_upgrades),
            (5_741_063, 11_478_080, 457)
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn bone_isolation_is_exclusive_to_the_skeleton() {
        let bones = ((1 << 11) - 1) | (3 << 23);
        assert!(bones_only(bones));
        assert!(!bones_only(0));
        let muscles = bones | (0b1101 << 11);
        assert!(locomotor_only(muscles));
        assert!(!locomotor_only(0));
        for layer in 0..26 {
            let bit = 1 << layer;
            assert_eq!(bones_only(bones | bit), bit & bones != 0);
            assert_eq!(bones_only(bit), bit & bones != 0);
            assert_eq!(locomotor_only(muscles | bit), bit & muscles != 0);
            assert_eq!(locomotor_only(bit), bit & muscles != 0);
        }
    }

    #[test]
    fn fractional_ribbons_never_occlude_the_rest_of_the_groom() {
        for transparent in [false, true] {
            let layer = DrawLayer::for_page(HAIR, transparent);
            assert_eq!(layer, DrawLayer::Fibre);
            assert!(!layer.writes_depth());
        }
        assert!(DrawLayer::for_page(0, false).writes_depth());
        assert!(DrawLayer::for_page(1 << 17, true).writes_depth());
    }

    #[test]
    #[ignore = "requires private Blender assembly, material samples and wgpu"]
    fn lod_geometry_and_guard() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let mut body = human_assembly::load_reader(
            &std::fs::read_to_string(dir.join("assembly/manifest.json")).unwrap(),
            std::fs::File::open(dir.join("assembly/data.bin")).unwrap(),
        )
        .unwrap();
        assert!(Lod::Viewport.validate(&body).is_err());
        body.skin_attributes = Some(
            std::fs::read(dir.join("skin/attributes.bin"))
                .unwrap()
                .into(),
        );
        body.tissue_attributes = Some(std::fs::read(dir.join("tissue/attributes.bin")).unwrap());
        let mut sizes = Vec::new();
        for lod in [Lod::Viewport, Lod::Full] {
            if lod == Lod::Full {
                human_assembly::quality::apply_reader(
                    &mut body,
                    &std::fs::read_to_string(dir.join("quality_mesh/render.json")).unwrap(),
                    std::fs::File::open(dir.join("quality_mesh/render.bin")).unwrap(),
                    None,
                )
                .unwrap();
                assert!(lod.validate(&body).is_err());
                body.render_tissue_attributes =
                    Some(std::fs::read(dir.join("tissue/render.bin")).unwrap());
                assert!(Lod::Viewport.validate(&body).is_err());
            } else {
                assert!(Lod::Full.validate(&body).is_err());
            }
            let mut gpu =
                pollster::block_on(Renderer::native_with_lod(480, 800, &body, lod)).unwrap();
            let mut triangles = [0usize; 3];
            for page in &gpu.pages {
                triangles[match page.bit {
                    0 => 0,
                    HAIR => 1,
                    _ => 2,
                }] += page.count as usize / 3;
            }
            assert_eq!(
                triangles,
                [24960, 2 * (1_433_542 - 204_380), lod.topology().1]
            );
            println!("{lod:?} {} geometry bytes", gpu.geometry_bytes());
            sizes.push(gpu.geometry_bytes());
            for mask in [0, ALL] {
                gpu.draw(0., 0., 1., mask).unwrap();
                let pixels = gpu.read_rgba().unwrap();
                for y in 427..439 {
                    for x in 241..252 {
                        let offset = 4 * (y * 480 + x);
                        assert_cloth(&pixels[offset..offset + 4]);
                    }
                }
            }
        }
        assert!(sizes[0] < sizes[1]);
    }

    #[test]
    fn sorted_layer_bits_are_disjoint() {
        assert_eq!(HAIR, 1 << 25);
        assert_eq!(ALL.count_ones(), 26);
        assert_eq!(ALL & HAIR, HAIR);
    }

    #[test]
    fn framing_contains_standing_body() {
        for pitch in [0., -0.1, 0.1] {
            let view = camera(0., pitch, 1., 0.6, false, 0.865);
            for x in [-0.38, 0.38] {
                for y in [-0.05, 1.78] {
                    for z in [-0.25, 0.25] {
                        for [a, b, c, scale] in &view[..3] {
                            assert!((scale * (a * x + b * (y - 0.865) + c * z)).abs() < 1.);
                        }
                    }
                }
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires the private Blender assembly and a wgpu adapter"]
    fn rendered_coverage() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/assembly");
        let manifest = std::fs::read_to_string(dir.join("manifest.json")).unwrap();
        let body = human_assembly::load_reader(
            &manifest,
            std::fs::File::open(dir.join("data.bin")).unwrap(),
        )
        .unwrap();
        let mut gpu = pollster::block_on(Renderer::native(480, 800, &body)).unwrap();
        assert!(
            gpu.pages
                .iter()
                .all(|p| p.index.size() + p.vertex.size() <= 32 << 20)
        );
        assert_eq!(gpu.pages.iter().map(|p| p.bit).fold(0, |a, b| a | b), ALL);
        assert_eq!(
            gpu.pages
                .iter()
                .filter(|p| p.bit != 0 && p.bit != HAIR)
                .map(|p| p.count / 3)
                .sum::<u32>(),
            13_408_377
        );
        assert_eq!(
            gpu.pages
                .iter()
                .filter(|p| p.bit == HAIR)
                .map(|p| p.count / 6)
                .sum::<u32>(),
            1_433_542 - 204_380
        );
        println!(
            "{} geometry bytes, {} pages",
            gpu.geometry_bytes(),
            gpu.pages.len()
        );
        let mut front = None;
        for (yaw, pitch, mask) in [
            (0., 0., ALL),
            (std::f32::consts::FRAC_PI_2, 0., ALL),
            (std::f32::consts::FRAC_PI_2, 0., 0),
            (std::f32::consts::FRAC_PI_2, 0., 1 << 8),
            (std::f32::consts::PI, 0., ALL),
            (0., 0., 0),
            (0., 0., HAIR),
            (0., 0., (1 << 11) - 1),
            (0., 0., ALL),
        ] {
            gpu.draw(yaw, pitch, 1., mask).unwrap();
            let pixels = gpu.read_rgba().unwrap();
            // Limbs can occlude the shorts from the side. Test its centre with
            // all covered masks except when a nearer limb is visible.
            if !locomotor_only(mask) && (yaw != std::f32::consts::FRAC_PI_2 || mask == 0) {
                for y in 427..439 {
                    for x in 241..252 {
                        let offset = 4 * (y * 480 + x);
                        assert_cloth(&pixels[offset..offset + 4]);
                    }
                }
            }
            if yaw == 0. && mask == 0 {
                let row = &pixels[4 * 480 * 430..];
                assert!(row[4 * 110] > 180);
                assert_cloth(&row[4 * 230..4 * 231]);
            }
            if yaw == 0. && mask == ALL {
                if let Some(prev) = &front {
                    assert!(prev == &pixels);
                }
                front = Some(pixels);
            }
        }
    }

    #[test]
    fn coverage_rejects_unverified_shifts() {
        assert!(pages::inside_guard([-0.224, 0.556, 0.211]));
        assert!(!pages::inside_guard([0., 0.519, 0.]));
        assert!(!pages::inside_guard([0., 1.101, 0.]));
        assert!(!pages::inside_guard([0.24, 0.8, 0.]));
        assert!(!pages::inside_guard([0., 0.8, 0.25]));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires private pinned state files and native GPU"]
    fn pose_coverage() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let manifest = std::fs::read_to_string(dir.join("assembly/manifest.json")).unwrap();
        for key in human_assembly::states::keys() {
            let mut body = human_assembly::load_reader(
                &manifest,
                std::fs::File::open(dir.join("assembly/data.bin")).unwrap(),
            )
            .unwrap();
            let data = std::fs::read(dir.join(format!("{key}.bin"))).unwrap();
            human_assembly::states::apply(&mut body, key, &data).unwrap();
            let mut gpu = pollster::block_on(Renderer::native(480, 800, &body)).unwrap();
            gpu.draw(0., 0., 1., ALL).unwrap();
            let frame = gpu.read_rgba().unwrap();
            assert!(frame.chunks_exact(4).all(|p| p[3] == 255));
            let [lo, hi] = gpu.bounds;
            let cx = (240. + 396. * (lo[0] + hi[0]) * 0.5).round() as usize;
            let cy = (400. + 396. * (0.865 - (lo[1] + hi[1]) * 0.5)).round() as usize;
            for y in cy - 3..cy + 3 {
                for x in cx - 3..cx + 3 {
                    let i = 4 * (y * 480 + x);
                    assert_cloth(&frame[i..i + 4]);
                }
            }
            gpu.draw_at(0.75, -0.52, 3., 0, (lo[1] + hi[1]) * 0.5)
                .unwrap();
            let close = gpu.read_rgba().unwrap();
            for y in 380..420 {
                for x in 220..260 {
                    let i = 4 * (y * 480 + x);
                    assert_cloth(&close[i..i + 4]);
                }
            }
            assert!(gpu.draw_at(0., 0., 1., ALL, f32::NAN).is_err());
            println!("{key} passed");
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "renders protected local material checks into .local/appearance"]
    fn inspect_materials() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let m = std::fs::read_to_string(dir.join("assembly/manifest.json")).unwrap();
        let mut body = human_assembly::load_reader(
            &m,
            std::fs::File::open(dir.join("assembly/data.bin")).unwrap(),
        )
        .unwrap();
        body.skin_attributes = Some(
            std::fs::read(dir.join("skin/attributes.bin"))
                .unwrap()
                .into(),
        );
        body.tissue_attributes = Some(std::fs::read(dir.join("tissue/attributes.bin")).unwrap());
        body.render_tissue_attributes = Some(std::fs::read(dir.join("tissue/render.bin")).unwrap());
        let quality = std::fs::read_to_string(dir.join("quality_mesh/render.json")).unwrap();
        let upgraded = human_assembly::quality::apply_reader(
            &mut body,
            &quality,
            std::fs::File::open(dir.join("quality_mesh/render.bin")).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(upgraded, human_assembly::quality::SURFACES);
        let mut gpu = pollster::block_on(Renderer::native(1100, 1200, &body)).unwrap();
        let out = dir.join("appearance");
        std::fs::create_dir_all(&out).unwrap();
        for (label, zoom, height, mask) in [
            ("assembly", 1., 0.865, ALL),
            ("head", 7., 1.598, ALL),
            ("eyes", 14., 1.598, ALL),
            ("muscles", 1., 0.865, 0x7ff | (1 << 14)),
        ] {
            gpu.draw_at(0., 0., zoom, mask, height).unwrap();
            let rgba = gpu.read_rgba().unwrap();
            assert!(rgba.chunks_exact(4).all(|px| px[3] == 255));
            std::fs::write(out.join(format!("gpu-{label}.rgba")), rgba).unwrap();
        }
    }
}
