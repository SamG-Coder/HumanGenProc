//! The private recording uses the evaluated Blender armature, recovered group
//! weights and original T09 vertex IDs. No rig data is needed to start Design.
use crate::{
    Pipeline, Renderer,
    pages::{HAIR, Page},
};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use wgpu::{self as gpu, BufferUsages as Usage, util::DeviceExt};

const SHA: &str = "dcd13d31749413c89ad42b9f7a616d766b4aa31d56d7d4ab893400b9143c9604";
const BONES: usize = 180;
const FRAMES: usize = 73;
const WORDS: usize = BONES * 8;
const PALETTE: usize = WORDS * 4;
const ARM: usize = 60;
const CLIP: usize = FRAMES * PALETTE + 4 * (BONES * 3 + ARM + 21 + FRAMES * ARM * 8);
mod fabric;
mod muscles;
mod rigid;
use fabric::Fabric;
const ROWS: u32 = 134_709 + 12_484;

struct Clip {
    rigid: rigid::Segments,
    ids: [usize; ARM],
    mix: [f32; 21],
    high: Vec<f32>,
    frames: Vec<f32>,
}

impl Clip {
    fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() <= CLIP + 64
            || !bytes.len().is_multiple_of(4)
            || !bytes.starts_with(b"HGW1")
            || format!("{:x}", Sha256::digest(bytes)) != SHA
        {
            return Err("Unrecognised or damaged Blender walk capture".into());
        }
        let mut words = bytes[bytes.len() - CLIP..]
            .chunks_exact(4)
            .map(|x| u32::from_le_bytes(x.try_into().unwrap()));
        let rigid = rigid::Segments::decode(&mut words)?;
        let ids = std::array::from_fn(|_| words.next().unwrap() as usize);
        let mut words = words.map(f32::from_bits);
        let mix = std::array::from_fn(|_| words.next().unwrap());
        let high = words.by_ref().take(FRAMES * ARM * 8).collect();
        let frames = words.collect();
        Ok(Self {
            rigid,
            ids,
            mix,
            high,
            frames,
        })
    }

    fn sample(&self, phase: f32, composition: u32) -> [f32; WORDS] {
        let u = phase * FRAMES as f32;
        let a = (u as usize) % FRAMES;
        let b = (a + 1) % FRAMES;
        let t = u.fract();
        // The extractor checks that the quaternions share a hemisphere.
        // Normalize each interpolated transform before applying skin weights.
        let mut out = [0.; WORDS];
        for (i, word) in out.iter_mut().enumerate() {
            let x = self.frames[a * WORDS + i];
            *word = x + t * (self.frames[b * WORDS + i] - x);
        }
        // Only the sixty recorded arm and hand transforms depend on
        // composition. The coefficients come from the original drivers.
        let mix = self.mix[(composition - 12) as usize];
        if mix > 0. {
            for (slot, id) in self.ids.iter().enumerate() {
                for k in 0..8 {
                    let start = self.high[(a * ARM + slot) * 8 + k];
                    let end = self.high[(b * ARM + slot) * 8 + k];
                    let word = &mut out[8 * id + k];
                    *word += mix * ((start + t * (end - start)) - *word);
                }
            }
        }
        if t != 0. || mix > 0. {
            for pose in out.chunks_exact_mut(8) {
                let scale = pose[..4].iter().map(|v| v * v).sum::<f32>().sqrt().recip();
                for v in pose {
                    *v *= scale;
                }
            }
        }
        out
    }
}

pub(super) struct Walk {
    pub table: gpu::Buffer,
    pub roots: gpu::Buffer,
    output: gpu::Buffer,
    shader: gpu::ShaderModule,
    compute: Option<(gpu::ComputePipeline, gpu::BindGroup)>,
    applied: Option<(f32, u32, bool, [f32; 4])>,
    pub(super) build_shape: [f32; 4],
    pub(super) muscles: muscles::Muscles,
    clip: Option<Clip>,
    anchors: Vec<Arc<[u32]>>,
    pub composition: u32,
    fabric: Option<Fabric>,
    drape: gpu::Buffer,
}

pub(super) fn bindings<'a>(
    camera: &'a gpu::Buffer,
    walk: &'a Walk,
) -> [gpu::BindGroupEntry<'a>; 5] {
    [
        gpu::BindGroupEntry {
            binding: 0,
            resource: camera.as_entire_binding(),
        },
        gpu::BindGroupEntry {
            binding: 3,
            resource: walk.table.as_entire_binding(),
        },
        gpu::BindGroupEntry {
            binding: 4,
            resource: walk.roots.as_entire_binding(),
        },
        gpu::BindGroupEntry {
            binding: 5,
            resource: walk.output.as_entire_binding(),
        },
        gpu::BindGroupEntry {
            binding: 9,
            resource: walk.drape.as_entire_binding(),
        },
    ]
}

pub(super) fn group(
    device: &gpu::Device,
    pipeline: &gpu::RenderPipeline,
    camera: &gpu::Buffer,
    walk: &Walk,
) -> gpu::BindGroup {
    device.create_bind_group(&gpu::BindGroupDescriptor {
        label: Some("Body camera and source walk"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &bindings(camera, walk),
    })
}

fn reserved(device: &gpu::Device, bytes: usize) -> gpu::Buffer {
    device.create_buffer(&gpu::BufferDescriptor {
        label: Some("Walk storage"),
        size: bytes as u64,
        usage: Usage::STORAGE | Usage::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Walk {
    pub(super) fn anchor_pose(&self, phase: f32, id: usize) -> ([f32; 4], [f32; 4]) {
        let clip = self
            .clip
            .as_ref()
            .expect("anchor_pose requires an installed walk");
        let pose = clip.sample(
            if phase.is_finite() {
                phase.rem_euclid(1.)
            } else {
                0.
            },
            self.composition,
        );
        let base = id * 8;
        (
            pose[base..base + 4].try_into().unwrap(),
            pose[base + 4..base + 8].try_into().unwrap(),
        )
    }

    pub fn new(device: &gpu::Device, shader: &gpu::ShaderModule) -> Self {
        Self {
            table: reserved(device, PALETTE + 16),
            roots: reserved(device, 4),
            output: reserved(device, 32),
            shader: shader.clone(),
            compute: None,
            applied: None,
            build_shape: [0.; 4],
            muscles: Default::default(),
            clip: None,
            anchors: vec![],
            composition: 12,
            fabric: None,
            drape: reserved(device, 32),
        }
    }

    pub fn set_state(&mut self, key: Option<&str>) {
        self.composition = key
            .and_then(|s| s.strip_prefix("fat/"))
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|n| (12..=32).contains(n))
            .unwrap_or(12);
    }

    // Body and beard edits may split the same guide bank into different
    // pages. Compare their shared owners, in the actual order of draws.
    fn sync_roots(
        &mut self,
        device: &gpu::Device,
        pages: &[Page],
        detail: Option<&crate::SkinDetail>,
    ) -> bool {
        let latest = detail
            .map(crate::SkinDetail::bindings)
            .into_iter()
            .chain(pages.iter().rev().filter_map(|p| p.walk_roots.as_ref()));
        if latest
            .clone()
            .map(Arc::as_ptr)
            .eq(self.anchors.iter().map(Arc::as_ptr))
        {
            return false;
        }
        self.anchors = latest.cloned().collect();
        let mut words = Vec::new();
        for group in &self.anchors {
            words.extend_from_slice(group);
        }
        words.push(0);
        self.roots = device.create_buffer_init(&gpu::util::BufferInitDescriptor {
            label: Some("Existing follicle attachments"),
            contents: bytemuck::cast_slice(&words),
            usage: Usage::STORAGE,
        });
        true
    }
}

impl Renderer {
    fn rebind_walk(&mut self) {
        // The fibre pass reads the cranium transform for generated cuts
        // and skin deformations plus follicle offsets for attached guides.
        // Refresh it on both walk installation and groom page replacement.
        for Pipeline {
            pipeline,
            group: binding,
        } in [&mut self.surfaces, &mut self.transparent, &mut self.fibres]
        {
            *binding = group(&self.device, pipeline, &self.camera, &self.recorded);
        }
    }

    /// Install one authenticated recording. The browser requests it only
    /// on the first Walk. A rejected recording never replaces a valid one.
    pub fn install_walk(&mut self, bytes: &[u8]) -> Result<(), String> {
        const BASE: usize = 8_497_604;
        let original = bytes.get(..BASE).ok_or("Truncated walk")?;
        let clip = Clip::decode(original)?;
        let mut data = original[..BASE - CLIP].to_vec();
        let muscles = muscles::Muscles::unpack(bytes, &mut data)?;
        let table = reserved(&self.device, PALETTE + data.len());
        self.queue.write_buffer(&table, PALETTE as u64, &data);
        let output = reserved(&self.device, ROWS as usize * 32);
        let pipeline = self
            .device
            .create_compute_pipeline(&gpu::ComputePipelineDescriptor {
                label: Some("Replay original skin weights"),
                layout: None,
                module: &self.recorded.shader,
                entry_point: Some("bind_recording"),
                compilation_options: Default::default(),
                cache: None,
            });
        let group = self.device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("Walk skinning"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                gpu::BindGroupEntry {
                    binding: 0,
                    resource: self.camera.as_entire_binding(),
                },
                gpu::BindGroupEntry {
                    binding: 3,
                    resource: table.as_entire_binding(),
                },
                gpu::BindGroupEntry {
                    binding: 6,
                    resource: output.as_entire_binding(),
                },
            ],
        });
        let fabric = Fabric::new(&self.device, &self.recorded.shader, &self.pages)?;
        self.recorded.drape = fabric.result.clone();
        self.recorded.fabric = Some(fabric);
        self.recorded.compute = Some((pipeline, group));
        self.recorded.output = output;
        self.recorded.applied = None;
        self.recorded.muscles = muscles;
        self.recorded.table = table;
        self.recorded.clip = Some(clip);
        self.recorded
            .sync_roots(&self.device, &self.pages, self.display.detail.as_ref());
        self.rebind_walk();
        Ok(())
    }

    pub fn has_walk(&self) -> bool {
        self.recorded.clip.is_some()
    }

    pub(super) fn prepare_bones(&mut self, time: f32) {
        let Some(clip) = &self.recorded.clip else {
            return;
        };
        let phase = if time.is_finite() {
            time.rem_euclid(1.)
        } else {
            0.
        };
        let pose = clip.sample(phase, self.recorded.composition);
        self.queue
            .write_buffer(&self.recorded.table, 0, bytemuck::cast_slice(&pose));
        // Returning to a surface view must evaluate that pose even when it
        // has the same phase as the last surface frame before isolation.
        self.recorded.applied = None;
    }

    pub(super) fn prepare_walk(&mut self, time: f32, encoder: &mut gpu::CommandEncoder) {
        if self
            .recorded
            .sync_roots(&self.device, &self.pages, self.display.detail.as_ref())
        {
            self.rebind_walk();
        }
        let Some(clip) = &mut self.recorded.clip else {
            return;
        };
        let phase = if time.is_finite() {
            time.rem_euclid(1.)
        } else {
            0.
        };
        let state = (
            phase,
            self.recorded.composition,
            self.thigh_registration,
            self.recorded.build_shape,
        );
        if self.recorded.applied != Some(state) {
            let pose = clip.sample(phase, self.recorded.composition);
            self.queue
                .write_buffer(&self.recorded.table, 0, bytemuck::cast_slice(&pose));
            let (pipeline, group) = self
                .recorded
                .compute
                .as_ref()
                .expect("Installed walk pipeline");
            let mut pass = encoder.begin_compute_pass(&gpu::ComputePassDescriptor::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(ROWS.div_ceil(128), 1, 1);
            drop(pass);
            let fabric = self
                .recorded
                .fabric
                .as_mut()
                .expect("Installed fabric pass");
            fabric.solve(
                encoder,
                &self.device,
                &self.camera,
                &self.recorded.table,
                &self.recorded.output,
                &self.pages,
            );
            self.recorded.applied = Some(state);
        }
    }
}

// The single draw instance tells the vertex shader which source table
// applies. Vertex indices stay local to their existing GPU buffers.
pub(super) fn draw_id(page: &Page, next_root: &mut u32) -> u32 {
    if let Some(roots) = &page.walk_roots {
        let start = *next_root;
        *next_root += roots.len() as u32;
        start + 5
    } else {
        match page.bit {
            0 => 2,
            0x80000 => 1, // T09
            0x1000 => 4,  // T02
            HAIR | 2 | 4 | 8 | 128 | 0x200000 | 0x400000 => 3,
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_walk_before_allocating() {
        assert!(Clip::decode(&[]).is_err());
        let mut bytes = vec![0; CLIP + 68];
        bytes[..4].copy_from_slice(b"HGW1");
        assert!(Clip::decode(&bytes).is_err());
    }

    #[test]
    fn interpolates_between_samples_and_around_the_seam() {
        let mut frames = vec![0.; FRAMES * WORDS];
        for (i, frame) in frames.chunks_exact_mut(WORDS).enumerate() {
            for pose in frame.chunks_exact_mut(8) {
                pose[3] = 1.;
                pose[4] = i as f32;
            }
        }
        let c = Clip {
            rigid: Default::default(),
            frames,
            ids: [0; ARM],
            mix: [0.; 21],
            high: vec![],
        };
        assert!((c.sample(0.34, 12)[4] - 24.82).abs() < 0.001);
        assert_eq!(c.sample(1., 12)[4], 0.);
        assert!((c.sample(0.995, 12)[4] - 26.28).abs() < 0.001);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod probe;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod groom_test;
