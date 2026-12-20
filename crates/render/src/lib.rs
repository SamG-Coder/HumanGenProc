//! Isolated chin patch viewport. Caller supplies an approved, cropped asset.
//! This renderer does not accept or mask a full character.
mod mesh;
mod upload;

use gpu::{BufferUsages as Usage, TextureFormat as Format};
use human_model::Patch;
use wgpu::{self as gpu, util::DeviceExt};

const DEPTH: Format = Format::Depth24Plus;
const SAMPLES: u32 = 4;

struct Targets {
    color: gpu::TextureView,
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
    fn new(device: &gpu::Device, w: u32, h: u32, format: Format) -> Self {
        let make = |format, sample_count, usage| {
            device.create_texture(&gpu::TextureDescriptor {
                label: Some("chin viewport"),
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
            color: make(format, SAMPLES, render).create_view(&Default::default()),
            depth: make(DEPTH, SAMPLES, render).create_view(&Default::default()),
            #[cfg(not(target_arch = "wasm32"))]
            output: make(format, 1, render | gpu::TextureUsages::COPY_SRC),
        }
    }
}

pub struct Renderer {
    device: gpu::Device,
    queue: gpu::Queue,
    pipeline: gpu::RenderPipeline,
    group: gpu::BindGroup,
    camera: gpu::Buffer,
    skin: gpu::Buffer,
    skin_index: gpu::Buffer,
    hair: gpu::Buffer,
    hair_index: gpu::Buffer,
    hair_count: u32,
    frame: mesh::Frame,
    patch: Patch,
    bytes: [u64; 3],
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
    pub async fn native(width: u32, height: u32, patch: &Patch) -> Result<Self, String> {
        Self::create(width, height, patch).await
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn web(canvas: web_sys::HtmlCanvasElement, patch: &Patch) -> Result<Self, String> {
        Self::create(canvas.width(), canvas.height(), patch, canvas).await
    }

    async fn create(
        width: u32,
        height: u32,
        patch: &Patch,
        #[cfg(target_arch = "wasm32")] canvas: web_sys::HtmlCanvasElement,
    ) -> Result<Self, String> {
        dimensions(width, height)?;
        patch.validate()?;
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
        let shader = device.create_shader_module(gpu::include_wgsl!("chin.wgsl"));
        let pipeline = device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
            label: Some("chin"),
            layout: None,
            vertex: gpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(gpu::VertexBufferLayout {
                    array_stride: size_of::<mesh::Vertex>() as u64,
                    step_mode: gpu::VertexStepMode::Vertex,
                    attributes: &gpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3],
                })],
            },
            primitive: Default::default(),
            depth_stencil: Some(gpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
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
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let camera = device.create_buffer(&gpu::BufferDescriptor {
            label: Some("camera"),
            size: 64,
            usage: Usage::UNIFORM | Usage::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[gpu::BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        let buffer = |label, usage, contents: &[u8]| {
            device.create_buffer_init(&gpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let skin = buffer(
            "skin",
            Usage::VERTEX,
            bytemuck::cast_slice(&mesh::skin(patch)),
        );
        let skin_index = buffer(
            "skin indices",
            Usage::INDEX,
            bytemuck::cast_slice(&patch.triangles),
        );
        let hair = buffer(
            "fibres",
            Usage::VERTEX | Usage::COPY_DST,
            bytemuck::cast_slice(&mesh::ribbons(patch)),
        );
        let indices = mesh::indices(patch);
        let hair_index = buffer(
            "ribbon indices",
            Usage::INDEX,
            bytemuck::cast_slice(&indices),
        );
        let bytes = [
            skin.size() + skin_index.size(),
            hair.size() + hair_index.size(),
            0,
        ];
        let targets = Targets::new(&device, width, height, format);
        Ok(Self {
            device,
            queue,
            pipeline,
            group,
            camera,
            skin,
            skin_index,
            hair,
            hair_index,
            hair_count: indices.len() as u32,
            frame: mesh::Frame::new(patch),
            patch: patch.clone(),
            bytes,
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

    /// Cumulative payload submitted for skin, fibres and camera, in bytes.
    pub fn upload_bytes(&self) -> [u64; 3] {
        self.bytes
    }

    pub fn draw(&mut self, patch: &Patch, yaw: f32, pitch: f32, zoom: f32) -> Result<(), String> {
        if !yaw.is_finite() || !pitch.is_finite() || !(0.01..=100.).contains(&zoom) {
            return Err("Invalid camera".into());
        }
        self.bytes[1] += upload::update(&mut self.patch, patch, |offset, data| {
            self.queue.write_buffer(&self.hair, offset, data);
        })?;
        self.redraw(yaw, pitch, zoom)
    }

    /// Present the last accepted geometry with a new camera. Only the uniform
    /// changes here. Use draw for every new, restored or cancelled edit.
    pub fn redraw(&mut self, yaw: f32, pitch: f32, zoom: f32) -> Result<(), String> {
        if !yaw.is_finite() || !pitch.is_finite() || !(0.01..=100.).contains(&zoom) {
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
        let camera = self.frame.camera(
            yaw,
            pitch,
            zoom,
            self.width as f32 / self.height as f32,
            !srgb,
        );
        self.queue
            .write_buffer(&self.camera, 0, bytemuck::bytes_of(&camera));
        self.bytes[2] += 64;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let [r, g, b] = if srgb {
                [0.004, 0.009, 0.014]
            } else {
                [0.051, 0.093, 0.123]
            };
            let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("chin preview"),
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view: &self.targets.color,
                    resolve_target: Some(&output),
                    depth_slice: None,
                    ops: gpu::Operations {
                        load: gpu::LoadOp::Clear(gpu::Color { r, g, b, a: 1. }),
                        store: gpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth,
                    depth_ops: Some(gpu::Operations {
                        load: gpu::LoadOp::Clear(1.),
                        store: gpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            for (vertex, index, count) in [
                (
                    &self.skin,
                    &self.skin_index,
                    self.patch.triangles.len() as u32 * 3,
                ),
                (&self.hair, &self.hair_index, self.hair_count),
            ] {
                pass.set_vertex_buffer(0, vertex.slice(..));
                pass.set_index_buffer(index.slice(..), gpu::IndexFormat::Uint32);
                pass.draw_indexed(0..count, 0, 0..1);
            }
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
