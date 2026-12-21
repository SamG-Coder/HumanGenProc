//! Evaluate the fixed tissue graph once, directly in its destination
//! vertex buffer. Leave the interleaved index ranges and eye draws intact.
use super::{Chunk, gpu};
use wgpu::util::DeviceExt;

pub(super) type Frame = [[f32; 4]; 4];

pub(super) struct Shader {
    pipeline: gpu::ComputePipeline,
    frames: gpu::Buffer,
}

pub(super) fn validate(frames: &[Frame]) -> bool {
    frames.len() == 2164
        && frames.iter().all(|f| {
            matches!(f[3][0], 0. | 1. | 2.)
                && f.iter()
                    .flatten()
                    .all(|x| x.is_finite() && x.abs() < 10000.)
        })
}

fn spans(chunk: &Chunk) -> Vec<[u32; 2]> {
    let mut base = 0;
    let mut result = Vec::new();
    for draw in &chunk.pages {
        for start in (0..draw.vertices).step_by(128) {
            result.push([
                base + 6 * start as u32,
                (draw.vertices - start).min(128) as u32,
            ]);
        }
        base += (draw.size() / 4) as u32;
    }
    result
}

impl Shader {
    pub(super) fn new(device: &gpu::Device, frames: &[Frame]) -> Self {
        let module = device.create_shader_module(gpu::ShaderModuleDescriptor {
            label: Some("Tissue grain"),
            source: gpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("../../tissue.wgsl"),
                    "\n",
                    include_str!("../../grain_upload.wgsl")
                )
                .into(),
            ),
        });
        let pipeline = device.create_compute_pipeline(&gpu::ComputePipelineDescriptor {
            label: Some("Material synthesis"),
            layout: None,
            module: &module,
            entry_point: Some("shade"),
            compilation_options: Default::default(),
            cache: None,
        });
        let frames = device.create_buffer_init(&gpu::util::BufferInitDescriptor {
            label: Some("Rest grain frames"),
            contents: bytemuck::cast_slice(frames),
            usage: gpu::BufferUsages::STORAGE,
        });
        Self { pipeline, frames }
    }

    pub(super) fn shade(
        &self,
        device: &gpu::Device,
        queue: &gpu::Queue,
        buffer: &gpu::Buffer,
        chunk: &Chunk,
    ) {
        let ranges = spans(chunk);
        let groups = device.create_buffer_init(&gpu::util::BufferInitDescriptor {
            label: Some("Tissue vertex ranges"),
            contents: bytemuck::cast_slice(&ranges),
            usage: gpu::BufferUsages::STORAGE,
        });
        let entries = [buffer, &groups, &self.frames];
        let group = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("Tissue inputs"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &std::array::from_fn::<_, 3, _>(|i| gpu::BindGroupEntry {
                binding: i as u32,
                resource: entries[i].as_entire_binding(),
            }),
        });
        let mut commands = device.create_command_encoder(&Default::default());
        {
            let mut pass = commands.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(ranges.len() as u32, 1, 1);
        }
        queue.submit([commands.finish()]);
    }
}

#[cfg(test)]
mod tests {
    use super::super::Draw;
    use super::*;
    #[test]
    fn spans_never_touch_indices_or_the_next_draw() {
        let draw = |vertices| Draw {
            layer: 14,
            transparent: false,
            vertices,
            triangles: 3,
            bounds: [[0.; 3]; 2],
        };
        let chunk = Chunk {
            bytes: 0,
            sha256: String::new(),
            pages: vec![draw(129), draw(128)],
        };
        assert_eq!(spans(&chunk), [[0, 128], [768, 1], [779, 128]]);
    }

    #[test]
    fn rejects_nonfinite_and_out_of_domain_frames() {
        let mut data = vec![[[0.; 4]; 4]; 2164];
        assert!(validate(&data));
        data[8][3][0] = 3.;
        assert!(!validate(&data));
        data[8][3][0] = f32::NAN;
        assert!(!validate(&data));
    }
}
