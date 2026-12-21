//! Native, full-detail, protected exterior interchange. Reuse the assembled
//! draw list, including the fitted cover, without exporting internal anatomy.
mod chart;
mod cover;
mod folds;
mod nails;
mod regions;
use crate::{BakeManifest, Renderer, STUDIO_SHADER, SkinDetail, pages, recorded};
use human_assembly::Assembly;
use std::io::Write;
use wgpu::{self as gpu, BufferUsages as Usage};

const SKIN: u32 = 1 << 19;
const SURFACE: u32 = SKIN | (3 << 21) | pages::HAIR;
const STRIDE: u64 = 48;

struct Draw {
    original_count: usize,
    vertices: Vec<[f32; 12]>,
    indices: Vec<u32>,
    registered: Vec<[u32; 6]>,
}

impl Draw {
    fn save(
        &mut self,
        page: &pages::Page,
        skin: &mut chart::Chart,
        out: &mut impl Write,
    ) -> Result<(), String> {
        let mapped = !self.registered.is_empty();
        if self.vertices.iter().flatten().any(|v| !v.is_finite())
            || (mapped && self.registered.len() != self.vertices.len())
            || self
                .indices
                .iter()
                .any(|&i| self.vertices.get(i as usize).is_none_or(|v| v[3] == 0.))
        {
            return Err("Invalid covered draw".into());
        }
        let uv = if page.bit == SKIN {
            skin.add(
                &self.registered,
                &mut self.vertices,
                &mut self.indices,
                self.original_count,
            )
        } else if mapped {
            chart::eyes(&self.registered, &self.vertices)
        } else {
            Vec::new()
        };
        words(
            out,
            &[
                page.bit,
                self.vertices.len() as u32,
                self.indices.len() as u32,
                u32::from(page.transparent) | (u32::from(mapped) << 1),
            ],
        )?;
        write(out, bytemuck::cast_slice(&self.vertices))?;
        words(out, &self.indices)?;
        write(out, bytemuck::cast_slice(&uv))?;
        Ok(())
    }
}

impl Renderer {
    /// Equivalent to web_lazy for an offline, full-detail exterior bake.
    pub async fn native_exterior(
        body: &Assembly,
        manifest: BakeManifest,
        detail: SkinDetail,
    ) -> Result<Self, String> {
        Self::create(256, 480, body, Some(manifest), true, Some(detail)).await
    }

    /// HGE2 contains the rest exterior and a lighting-independent skin map.
    pub fn write_exterior(
        &mut self,
        out: &mut impl Write,
        seed: u32,
        delta: f32,
        composition: [f32; 4],
        short_cover: bool,
    ) -> Result<(), String> {
        if self.pose != crate::Pose::Rest || self.jaw != crate::jaw::Jaw::default() {
            return Err("Exterior export requires a closed mouth in the rest pose".into());
        }
        self.draw_scaled(0., 0., 1., SURFACE, 0.86, [0., 0.], delta, composition)?;
        let pages: Vec<_> = self
            .pages
            .iter()
            .chain(&self.optics)
            .chain(self.haircut.page())
            .filter(|p| p.bit == 0 || (p.bit & SURFACE) != 0)
            .collect();
        let mask = pages.iter().fold(0, |mask, p| mask | p.bit);
        if mask != SURFACE || !pages.iter().any(|p| p.bit == 0) || self.optics.is_empty() {
            return Err("Missing exterior surface, groom, eyes or fitted cover".into());
        }
        let source = format!(
            "{STUDIO_SHADER}\n{}\n{}",
            include_str!("exterior.wgsl"),
            concat!(
                include_str!("exterior/detail.wgsl"),
                "\n",
                include_str!("exterior/eyes.wgsl"),
                "\n",
                include_str!("exterior/body.wgsl"),
                "\n",
                include_str!("exterior/balance.wgsl"),
                "\n",
                include_str!("exterior/extremities.wgsl"),
                "\n",
                include_str!("exterior/contours.wgsl")
            )
        );
        let module = self
            .device
            .create_shader_module(gpu::ShaderModuleDescriptor {
                label: Some("Rest exterior"),
                source: gpu::ShaderSource::Wgsl(source.into()),
            });
        let pipeline = self
            .device
            .create_compute_pipeline(&gpu::ComputePipelineDescriptor {
                label: Some("Evaluate full-detail exterior vertices"),
                module: &module,
                layout: None,
                entry_point: Some("snapshot"),
                compilation_options: Default::default(),
                cache: None,
            });
        let mut skin = chart::Chart::default();
        write(out, b"HGE2")?;
        words(out, &[seed, pages.len() as u32, delta.to_bits()])?;
        let mut short = if short_cover {
            let page = pages
                .iter()
                .find(|p| p.bit == 0)
                .ok_or("Missing fitted cover")?;
            Some(cover::Fit::cut(self.copy_page(&pipeline, page)?, delta)?)
        } else {
            None
        };
        for page in pages {
            if let Some(fit) = &mut short
                && page.bit == 0
            {
                fit.liner.save(page, &mut skin, out)?;
                continue;
            }
            let mut draw = self.copy_page(&pipeline, page)?;
            if page.bit == SKIN {
                folds::relax(&mut draw)?;
                if let Some(fit) = &short {
                    fit.extend_legs(&mut draw)?;
                }
            }
            draw.save(page, &mut skin, out)?;
        }
        self.write_detail(&module, skin, out)
    }

    fn copy_page(
        &self,
        pipeline: &gpu::ComputePipeline,
        page: &pages::Page,
    ) -> Result<Draw, String> {
        let (start, vertex_bytes, index) =
            page.baked.as_ref().map_or((0, page.vertex.size(), 0), |s| {
                (s.start, s.indices - s.start, s.indices)
            });
        let vertices = vertex_bytes / 24;
        let size = vertices * STRIDE;
        let short = page.index_format == gpu::IndexFormat::Uint16;
        let bytes = u64::from(page.count) * if short { 2 } else { 4 };
        let padded = bytes.next_multiple_of(4);
        if vertices == 0
            || !vertex_bytes.is_multiple_of(24)
            || !page.count.is_multiple_of(3)
            || size > self.device.limits().max_storage_buffer_binding_size
        {
            return Err(format!("Invalid exterior page size {vertices}"));
        }
        let make = |label, size, usage| {
            self.device.create_buffer(&gpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let source = make("Rest draw", vertex_bytes, Usage::STORAGE | Usage::COPY_DST);
        let result = make("Evaluated vertices", size, Usage::STORAGE | Usage::COPY_SRC);
        let registered = if page.bit & (SKIN | (3 << 21)) != 0 {
            vertex_bytes
        } else {
            0
        };
        let staging = make(
            "Exterior readback",
            size + padded + registered,
            Usage::MAP_READ | Usage::COPY_DST,
        );
        let mut entries = recorded::bindings(&self.camera, &self.recorded).to_vec();
        for (binding, buffer) in [(13, &source), (14, &result)] {
            entries.push(gpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            });
        }
        let group = self.device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("Exterior page"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&page.vertex, start, &source, 0, vertex_bytes);
        encoder.copy_buffer_to_buffer(&page.index, index, &staging, size, padded);
        if registered != 0 {
            encoder.copy_buffer_to_buffer(&page.vertex, start, &staging, size + padded, registered);
        }
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups((vertices as u32).div_ceil(128), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&result, 0, &staging, 0, size);
        self.queue.submit([encoder.finish()]);
        let data = self.readback(&staging)?;
        let (vs, idx) = data.split_at(size as usize);
        let vertices: &[[f32; 12]] = bytemuck::cast_slice(vs);
        let indices = indices(&idx[..bytes as usize], short, vertices)?;
        Ok(Draw {
            original_count: vertices.len(),
            vertices: vertices.to_vec(),
            indices,
            registered: bytemuck::cast_slice(&idx[padded as usize..]).to_vec(),
        })
    }

    fn readback(&self, staging: &gpu::Buffer) -> Result<gpu::BufferView, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        staging.slice(..).map_async(gpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(gpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        staging
            .slice(..)
            .get_mapped_range()
            .map_err(|e| e.to_string())
    }

    fn write_detail(
        &self,
        module: &gpu::ShaderModule,
        skin: chart::Chart,
        out: &mut impl Write,
    ) -> Result<(), String> {
        use gpu::util::DeviceExt;
        let n = chart::SIZE;
        if skin.samples.len() != (n * chart::HEIGHT) as usize
            || skin
                .samples
                .iter()
                .any(|p| !p.iter().all(|x| x.is_finite()))
        {
            return Err("Missing or invalid skin samples".into());
        }
        let pipeline = self
            .device
            .create_compute_pipeline(&gpu::ComputePipelineDescriptor {
                label: Some("Rest-space pigment and normal map"),
                module,
                layout: None,
                entry_point: Some("detail_map"),
                compilation_options: Default::default(),
                cache: None,
            });
        let points = self
            .device
            .create_buffer_init(&gpu::util::BufferInitDescriptor {
                label: Some("Registered positions"),
                contents: bytemuck::cast_slice(&skin.samples),
                usage: Usage::STORAGE,
            });
        let size = u64::from(n * chart::HEIGHT) * 8;
        let make = |usage| {
            self.device.create_buffer(&gpu::BufferDescriptor {
                label: Some("Skin material"),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let material = make(Usage::STORAGE | Usage::COPY_SRC);
        let staging = make(Usage::MAP_READ | Usage::COPY_DST);
        let group = self.device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("Skin detail"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[(0, &self.camera), (15, &points), (16, &material)].map(|(binding, b)| {
                gpu::BindGroupEntry {
                    binding,
                    resource: b.as_entire_binding(),
                }
            }),
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(n / 8, chart::HEIGHT / 8, 1);
        }
        encoder.copy_buffer_to_buffer(&material, 0, &staging, 0, size);
        self.queue.submit([encoder.finish()]);
        words(out, &[n, chart::HEIGHT])?;
        write(out, &self.readback(&staging)?)
    }
}

fn indices(raw: &[u8], short: bool, vertices: &[[f32; 12]]) -> Result<Vec<u32>, String> {
    if vertices.iter().flatten().any(|v| !v.is_finite()) {
        return Err("Non-finite exterior vertex".into());
    }
    if raw.is_empty() || !raw.len().is_multiple_of(if short { 6 } else { 12 }) {
        return Err("Incomplete exterior triangle".into());
    }
    let mut values: Vec<u32> = if short {
        bytemuck::cast_slice::<_, u16>(raw)
            .iter()
            .copied()
            .map(u32::from)
            .collect()
    } else {
        bytemuck::cast_slice(raw).to_vec()
    };
    if values.iter().any(|&i| i as usize >= vertices.len()) {
        return Err("Out-of-range exterior index".into());
    }
    // Never connect a boundary triangle to a redacted vertex at the origin.
    let mut count = 0;
    for i in (0..values.len()).step_by(3) {
        if values[i..i + 3]
            .iter()
            .all(|&k| vertices[k as usize][3] != 0.)
        {
            values.copy_within(i..i + 3, count);
            count += 3;
        }
    }
    values.truncate(count);
    Ok(values)
}
fn write(out: &mut impl Write, bytes: &[u8]) -> Result<(), String> {
    out.write_all(bytes).map_err(|e| e.to_string())
}
fn words(out: &mut impl Write, words: &[u32]) -> Result<(), String> {
    write(out, bytemuck::cast_slice(words))
}

#[test]
fn guarded_triangles_and_range_checks_apply_to_both_index_formats() {
    let mut v = [[1.; 12]; 4];
    v[1] = [0.; 12];
    let short = [0u16, 2, 1, 0, 2, 3];
    let long = short.map(u32::from);
    for (raw, narrow) in [
        (bytemuck::cast_slice(&short), true),
        (bytemuck::cast_slice(&long), false),
    ] {
        assert_eq!(indices(raw, narrow, &v).unwrap(), [0, 2, 3]);
        assert!(indices(raw, narrow, &v[..3]).is_err());
        assert!(indices(&raw[..raw.len() - 1], narrow, &v).is_err());
    }
}
