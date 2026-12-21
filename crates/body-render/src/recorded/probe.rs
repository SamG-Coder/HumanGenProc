//! Compute-only regression against protected, evaluated T09 positions.
//! No images are drawn and no source positions leave the private work area.
use super::*;
use crate::{Appearance, Pose};
use glam::Vec3;
use std::{fs, path::Path, sync::mpsc};

const POINTS: usize = 134_709;
const BYTES: u64 = POINTS as u64 * 16;
const CLOTH: usize = 12_484;
const CLOTH_BYTES: u64 = CLOTH as u64 * 16;
const T09: u32 = 1 << 19;
const NAMES: [&str; 5] = [
    "all skin",
    "right knee",
    "left knee",
    "right thigh",
    "left thigh",
];

// Same WGSL function and draw ID as the actual T09 vertex shader. Input
// positions are in draw order, while Blender exports in source order.
const PROBE: &str = concat!(
    include_str!("../body.wgsl"),
    "\n",
    include_str!("../portrait.wgsl"),
    "\n",
    include_str!("../jaw.wgsl"),
    "\n",
    include_str!("../motion.wgsl"),
    "\n",
    include_str!("../recorded.wgsl"),
    "\n",
    include_str!("fabric.wgsl"),
    "\n",
    include_str!("../knit.wgsl"),
    "\n",
    include_str!("../colour.wgsl"),
    "\n",
    r#"
@group(0) @binding(7) var<storage,read> points: array<vec4f>;
@group(0) @binding(8) var<storage,read_write> posed_points: array<vec4f>;

@compute @workgroup_size(128)
fn probe(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x;
    if i < arrayLength(&points) {
        let p = points[i];
        let result = recorded_vertex(p.xyz,vec3f(0.,1.,0.),u32(p.w),i);
        posed_points[i] = vec4f(result.position,1.);
    }
    // Read the final draw buffer only for the full dispatch. Compare it
    // with the unrelaxed attachment at this phase, before fabric solving.
    if i < recording.data[2] && arrayLength(&deformations) > recording.data[1] {
        let rest = fabric_rest(i);
        let anchor = recorded_vertex(rest,vec3f(0.,1.,0.),2u,i).position;
        let panel = fitted_cloth[i];
        let pin = (recording.data[recording.data[10]+i] & 0x80000000u) != 0u;
        posed_points[arrayLength(&points)+i] = vec4f(
            1000.*distance(panel.position.xyz,anchor),
            1000.*distance(panel.position.xyz,rest),
            length(panel.normal.xyz),select(0.,1.,pin));
    }
}
"#
);

fn binding(binding: u32, buffer: &gpu::Buffer) -> gpu::BindGroupEntry<'_> {
    gpu::BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

fn dispatch(
    encoder: &mut gpu::CommandEncoder,
    pipeline: &gpu::ComputePipeline,
    group: &gpu::BindGroup,
) {
    let mut pass = encoder.begin_compute_pass(&Default::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.dispatch_workgroups((POINTS as u32).div_ceil(128), 1, 1);
}

// Dispatch a second bind with no room for any garment rows. The native
// shader bounds its row count by arrayLength, including the last workgroup.
struct Probe {
    skin_only: gpu::BindGroup,
    pipeline: gpu::ComputePipeline,
    read: [gpu::BindGroup; 2],
    positions: gpu::Buffer,
    copy: gpu::Buffer,
}

impl Probe {
    fn new(r: &Renderer, input: &[[f32; 4]]) -> Self {
        let walk = &r.recorded;
        let device = &r.device;
        let independent = reserved(device, POINTS * 32);
        let (bind, _) = walk.compute.as_ref().unwrap();
        let skin_only = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("Skin-only bind"),
            layout: &bind.get_bind_group_layout(0),
            entries: &[
                binding(0, &r.camera),
                binding(3, &walk.table),
                binding(6, &independent),
            ],
        });
        let shader = device.create_shader_module(gpu::ShaderModuleDescriptor {
            label: Some("T09 position audit"),
            source: gpu::ShaderSource::Wgsl(PROBE.into()),
        });
        let pipeline = device.create_compute_pipeline(&gpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &shader,
            entry_point: Some("probe"),
            compilation_options: Default::default(),
            cache: None,
        });
        let points = device.create_buffer_init(&gpu::util::BufferInitDescriptor {
            label: None,
            usage: Usage::STORAGE,
            contents: bytemuck::cast_slice(input),
        });
        let positions = device.create_buffer(&gpu::BufferDescriptor {
            label: None,
            size: BYTES + CLOTH_BYTES,
            usage: Usage::STORAGE | Usage::COPY_SRC,
            mapped_at_creation: false,
        });
        let copy = device.create_buffer(&gpu::BufferDescriptor {
            label: None,
            size: 2 * BYTES + CLOTH_BYTES,
            usage: Usage::COPY_DST | Usage::MAP_READ,
            mapped_at_creation: false,
        });
        let garment = r
            .pages
            .iter()
            .find(|p| p.bit == 0 && p.vertex.size() == CLOTH as u64 * 24)
            .unwrap();
        assert_eq!(draw_id(garment, &mut 0), 2);
        assert_eq!(walk.drape.size(), CLOTH as u64 * 32);
        let read = [&independent, &walk.output].map(|poses| {
            device.create_bind_group(&gpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    binding(3, &walk.table),
                    binding(0, &r.camera),
                    binding(4, &walk.roots),
                    binding(5, poses),
                    binding(7, &points),
                    binding(8, &positions),
                    binding(9, &walk.drape),
                    binding(10, &garment.vertex),
                ],
            })
        });
        Self {
            skin_only,
            pipeline,
            read,
            positions,
            copy,
        }
    }

    fn frame(&self, r: &mut Renderer, sample: usize, cloth: &mut Cloth) -> Vec<[f32; 4]> {
        let mut encoder = r.device.create_command_encoder(&Default::default());
        r.prepare_walk(sample as f32 / FRAMES as f32, &mut encoder);
        assert_eq!(
            r.recorded.fabric.as_ref().unwrap().solves,
            sample as u32 + 1
        );
        dispatch(
            &mut encoder,
            &r.recorded.compute.as_ref().unwrap().0,
            &self.skin_only,
        );
        for (i, group) in self.read.iter().enumerate() {
            dispatch(&mut encoder, &self.pipeline, group);
            encoder.copy_buffer_to_buffer(&self.positions, 0, &self.copy, i as u64 * BYTES, BYTES);
        }
        encoder.copy_buffer_to_buffer(&self.positions, BYTES, &self.copy, 2 * BYTES, CLOTH_BYTES);
        r.queue.submit([encoder.finish()]);
        let (tx, rx) = mpsc::channel();
        self.copy
            .slice(..)
            .map_async(gpu::MapMode::Read, move |x| tx.send(x).unwrap());
        r.device.poll(gpu::PollType::wait_indefinitely()).unwrap();
        rx.recv().unwrap().unwrap();
        let mapped = self.copy.slice(..).get_mapped_range().unwrap();
        let (body, panels) = mapped.split_at(2 * BYTES as usize);
        let (skin, full) = body.split_at(BYTES as usize);
        cloth.add(bytemuck::cast_slice(panels), sample);
        assert!(full == skin, "Fabric altered T09 at sample {sample}");
        let xyz = bytemuck::cast_slice(full).to_vec();
        drop(mapped);
        self.copy.unmap();
        xyz
    }
}

#[derive(Default)]
struct Cloth {
    free: Vec<f32>,
    pin_drift: f32,
    pin_travel: f32,
}

impl Cloth {
    fn add(&mut self, rows: &[[f32; 4]], sample: usize) {
        let mut pins = 0;
        let start = self.free.len();
        for &[drift, travel, normal, pin] in rows {
            assert!(drift.is_finite() && travel.is_finite() && (normal - 1.).abs() < 0.001);
            if pin == 1. {
                pins += 1;
                self.pin_drift = self.pin_drift.max(drift);
                self.pin_travel = self.pin_travel.max(travel);
            } else {
                self.free.push(drift);
            }
        }
        assert_eq!(pins, 325, "Original rim and cap attachments changed");
        if sample == 25 {
            Self::report("source frame 71", &mut self.free[start..]);
        }
    }

    fn report(label: &str, free: &mut [f32]) {
        let (p95, peak) = metrics(free);
        println!(
            "{label} free panels: {} points, relaxation p95 {p95:.4} mm, peak {peak:.4} mm",
            free.len()
        );
        // Detect both a bypassed solve and runaway displacement.
        // Free vertices now travel up to 18.09 mm at the original swing.
        // Detect bypasses as well as movement outside the calibrated range.
        assert!(
            (2.0..3.0).contains(&p95) && peak < 19.,
            "Unexpected fabric relaxation"
        );
    }

    fn check(&mut self) {
        Self::report("cycle", &mut self.free);
        println!(
            "cycle pins: peak drift {:.6} mm, peak travel from rest {:.4} mm",
            self.pin_drift, self.pin_travel
        );
        assert!(self.pin_drift < 0.001, "A pinned rim or cap detached");
        assert!(self.pin_travel > 100., "Garment did not follow the stride");
    }
}

fn metrics(values: &mut [f32]) -> (f32, f32) {
    values.sort_unstable_by(f32::total_cmp);
    let rank = (values.len() - 1) * 95;
    let low = values[rank / 100];
    let high = values[rank / 100 + 1];
    let p95 = low + (high - low) * (rank % 100) as f32 * 0.01;
    (p95, values[values.len() - 1])
}

#[derive(Default)]
struct Errors([Vec<f32>; 5]);

impl Errors {
    fn add(&mut self, [x, y, _, _]: [f32; 4], err: f32) {
        assert!(err.is_finite());
        self.0[0].push(err);
        let side = usize::from(x > 0.);
        // Rest-space bands. Keep the measured knee and the exposed
        // upper section of the thigh separate on each side.
        if (0.425..0.525).contains(&y) {
            self.0[1 + side].push(err);
        } else if (0.575..0.625).contains(&y) {
            self.0[3 + side].push(err);
        }
    }

    fn report(&mut self, label: &str, frames: usize) {
        // Regression ceilings in millimetres for this pinned 14% capture.
        // Apply separate ceilings to the knee and thigh bands.
        let limits = [
            (0.05, 1.2),
            (0.25, 1.),
            (0.25, 1.),
            (0.20, 0.70),
            (0.20, 0.70),
        ];
        let counts = [POINTS - 8, 1226, 1340, 671, 685];
        for (i, region) in self.0.iter_mut().enumerate() {
            let name = NAMES[i];
            let n = region.len();
            assert_eq!(n, counts[i] * frames, "Changed {name} sample count");
            let (p95, peak) = metrics(region);
            println!("{label} {name}: {n} points, p95 {p95:.4} mm, peak {peak:.4} mm");
            let (max_p95, max_peak) = limits[i];
            assert!(
                p95 <= max_p95 && peak <= max_peak,
                "{label} {name} diverged from Blender"
            );
        }
    }
}

#[test]
#[ignore = "private 14% Blender T09 snapshots, recorded walk and WebGPU required"]
fn replay_skin_against_blender() {
    let local = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let work = local.join("skeleton-original");
    let mut body = human_assembly::load_reader(
        &fs::read_to_string(local.join("assembly/manifest.json")).unwrap(),
        fs::File::open(local.join("assembly/data.bin")).unwrap(),
    )
    .unwrap();
    human_assembly::states::apply(
        &mut body,
        "fat/14",
        &fs::read(local.join("fat/14.bin")).unwrap(),
    )
    .unwrap();
    body.skin_attributes = Some(fs::read(local.join("skin/attributes.bin")).unwrap().into());
    body.tissue_attributes = Some(fs::read(local.join("tissue/attributes.bin")).unwrap());
    let mut r = pollster::block_on(Renderer::native(32, 32, &body)).unwrap();
    r.install_walk(&fs::read(work.join("walk-muscles.bin")).unwrap())
        .unwrap();
    assert_eq!(r.recorded.composition, 14);
    let mut scene = Appearance::default().scene(Pose::Rest, [[0.; 4]; 7]);
    scene[13] = [2., 0.1, 0., 0.];
    r.queue
        .write_buffer(&r.camera, 0, bytemuck::cast_slice(&scene[..]));

    let mesh = &body.meshes[1652];
    assert!(mesh.layer.starts_with("T09") && mesh.vertices.len() == POINTS);
    let page = r.pages.iter().find(|p| p.bit == T09).unwrap();
    let id = draw_id(page, &mut 0);
    assert_eq!(id, 1);
    assert_eq!(page.vertex.size(), POINTS as u64 * 24);
    let mut seen = vec![false; POINTS];
    let order: Vec<_> = mesh
        .triangles
        .iter()
        .flatten()
        .map(|&i| i as usize)
        .filter(|&i| !std::mem::replace(&mut seen[i], true))
        .collect();
    assert_eq!(order.len(), POINTS);
    let input: Vec<_> = order
        .iter()
        .map(|&i| {
            let [x, y, z] = mesh.vertices[i];
            [x, y, z, id as f32]
        })
        .collect();
    drop(body);
    let probe = Probe::new(&r, &input);
    let mut cloth = Cloth::default();
    let mut cycle = Errors::default();
    let mut focus = Errors::default();
    for sample in 0..FRAMES {
        let reference = fs::read(work.join(format!("corrected/{sample:03}.bin"))).unwrap();
        assert_eq!(reference.len(), POINTS * 12);
        let output = probe.frame(&mut r, sample, &mut cloth);
        for (slot, &source) in order.iter().enumerate() {
            // Eight fitting helpers have no bone influences.
            if source < 8 {
                continue;
            }
            let [x, y, z, ok] = output[slot];
            assert_eq!(ok, 1.);
            let expected = Vec3::from_array(std::array::from_fn(|axis| {
                let offset = 12 * source + 4 * axis;
                f32::from_le_bytes(reference[offset..offset + 4].try_into().unwrap())
            }));
            let err = Vec3::new(x, y, z).distance(expected) * 1000.;
            cycle.add(input[slot], err);
            if sample == 25 {
                focus.add(input[slot], err);
            }
        }
    }
    cloth.check();
    focus.report("source frame 71", 1);
    cycle.report("cycle", FRAMES);
}
