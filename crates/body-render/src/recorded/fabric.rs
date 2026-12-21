//! The two panel buffers are disjoint from the walk and T09 buffers.
//! Reuse a solved pose on camera changes. Rebind after a composition edit.
use super::{Page, gpu, reserved};

const POINTS: u32 = 12_484;
// An even number leaves the last free buffer for the final normal pass.
const ITERATIONS: usize = 12;

struct Pass {
    pipeline: gpu::ComputePipeline,
    groups: Vec<gpu::BindGroup>,
}

impl Pass {
    fn new(device: &gpu::Device, shader: &gpu::ShaderModule, name: &'static str) -> Self {
        Self {
            pipeline: device.create_compute_pipeline(&gpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: None,
                module: shader,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            }),
            groups: vec![],
        }
    }

    fn bind(&self, device: &gpu::Device, parts: &[(u32, &gpu::Buffer)]) -> gpu::BindGroup {
        let entries: Vec<_> = parts
            .iter()
            .map(|&(binding, buffer)| gpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("One-way fabric"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        })
    }

    fn run(&self, encoder: &mut gpu::CommandEncoder, index: usize) {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.groups[index], &[]);
        pass.dispatch_workgroups(POINTS.div_ceil(128), 1, 1);
    }
}

pub(super) struct Fabric {
    follow: Pass,
    relax: Pass,
    finish: Pass,
    pattern: Option<gpu::Buffer>,
    scratch: gpu::Buffer,
    pub result: gpu::Buffer,
    #[cfg(test)]
    pub solves: u32,
}

fn garment(pages: &[Page]) -> Option<&gpu::Buffer> {
    pages
        .iter()
        .find(|p| p.bit == 0 && p.vertex.size() == u64::from(POINTS) * 24)
        .map(|p| &p.vertex)
}

impl Fabric {
    pub fn new(
        device: &gpu::Device,
        shader: &gpu::ShaderModule,
        pages: &[Page],
    ) -> Result<Self, String> {
        garment(pages).ok_or("Garment does not match the captured walk")?;
        Ok(Self {
            follow: Pass::new(device, shader, "fabric_follow"),
            relax: Pass::new(device, shader, "fabric_relax"),
            finish: Pass::new(device, shader, "fabric_finish"),
            pattern: None,
            scratch: reserved(device, POINTS as usize * 32),
            result: reserved(device, POINTS as usize * 32),
            #[cfg(test)]
            solves: 0,
        })
    }

    pub fn solve(
        &mut self,
        encoder: &mut gpu::CommandEncoder,
        device: &gpu::Device,
        camera: &gpu::Buffer,
        table: &gpu::Buffer,
        body: &gpu::Buffer,
        pages: &[Page],
    ) {
        let pattern = garment(pages).expect("Installed garment");
        if self.pattern.as_ref() != Some(pattern) {
            self.pattern = Some(pattern.clone());
            let a = &self.scratch;
            let b = &self.result;
            self.follow.groups = vec![self.follow.bind(
                device,
                &[(0, camera), (3, table), (5, body), (10, pattern), (12, a)],
            )];
            self.relax.groups = [(a, b), (b, a)]
                .map(|(input, out)| {
                    self.relax.bind(
                        device,
                        &[
                            (0, camera),
                            (3, table),
                            (5, body),
                            (10, pattern),
                            (11, input),
                            (12, out),
                        ],
                    )
                })
                .to_vec();
            self.finish.groups = vec![self.finish.bind(device, &[(3, table), (11, a), (12, b)])];
        }
        self.follow.run(encoder, 0);
        for i in 0..ITERATIONS {
            self.relax.run(encoder, i % 2);
        }
        self.finish.run(encoder, 0);
        #[cfg(test)]
        {
            self.solves += 1;
        }
    }
}
