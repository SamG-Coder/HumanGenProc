use glam::Vec3;
use human_assembly::Assembly;
use std::collections::BTreeSet;
use wgpu::{self as gpu, util::DeviceExt};

pub const HAIR: u32 = 1 << 25;
pub const ALL: u32 = (HAIR << 1) - 1;

pub fn layer_names(body: &Assembly) -> Vec<String> {
    body.meshes
        .iter()
        .map(|m| m.layer.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

pub struct Page {
    pub vertex: gpu::Buffer,
    pub index: gpu::Buffer,
    pub count: u32,
    pub bit: u32,
}

// 20-byte interleaved vertex, with signed normalized direction and linear RGBA.
// Alpha encodes material class in the vertex buffer. The output is always opaque.
fn vertex(p: [f32; 3], n: Vec3, colour: [u8; 4]) -> [u32; 5] {
    let [x, y, z] = p.map(f32::to_bits);
    let [a, b, c] = n.to_array().map(|v| (v * 127.).round() as i8 as u8);
    [
        x,
        y,
        z,
        u32::from_ne_bytes([a, b, c, 0]),
        u32::from_ne_bytes(colour),
    ]
}

fn colour(layer: &str) -> [u8; 4] {
    let c = match layer.split_whitespace().next().unwrap_or_default() {
        "T01" => [90, 156, 175],
        "T02" => [226, 151, 46],
        "T03" => [122, 145, 177],
        "T04" => [168, 33, 26],
        "T05" => [116, 8, 19],
        "T06" => [21, 130, 109],
        "T07" => [235, 165, 77],
        "T08" => [134, 48, 61],
        "T09" => [111, 133, 147],
        "T10" => [151, 120, 102],
        "T11" | "T12" => [170, 211, 210],
        _ => [213, 184, 142],
    };
    [c[0], c[1], c[2], 255]
}

const LIMIT: usize = 32 * 1024 * 1024;
#[derive(Default)]
struct Batch {
    vertices: Vec<[u32; 5]>,
    indices: Vec<u32>,
}
impl Batch {
    fn flush(&mut self, device: &gpu::Device, out: &mut Vec<Page>, bit: u32) {
        if self.indices.is_empty() {
            return;
        }
        let upload = |usage, contents: &[u8]| {
            device.create_buffer_init(&gpu::util::BufferInitDescriptor {
                label: Some("Assembly page"),
                usage,
                contents,
            })
        };
        out.push(Page {
            vertex: upload(
                gpu::BufferUsages::VERTEX,
                bytemuck::cast_slice(&self.vertices),
            ),
            index: upload(
                gpu::BufferUsages::INDEX,
                bytemuck::cast_slice(&self.indices),
            ),
            count: self.indices.len() as u32,
            bit,
        });
        self.vertices.clear();
        self.indices.clear();
    }

    fn append(
        &mut self,
        device: &gpu::Device,
        out: &mut Vec<Page>,
        bit: u32,
        vertices: usize,
        indices: usize,
    ) -> Result<u32, String> {
        let size = vertices * 20 + indices * 4;
        if size > LIMIT {
            return Err("Object exceeds a 32 MiB page".into());
        }
        if self.vertices.len() * 20 + self.indices.len() * 4 + size > LIMIT {
            self.flush(device, out, bit);
        }
        Ok(self.vertices.len() as u32)
    }
}

pub fn upload(device: &gpu::Device, body: &Assembly) -> Result<Vec<Page>, String> {
    let names = layer_names(body);
    if names.len() != 25 || body.meshes.len() != 2164 || body.hair.len() != 22 {
        return Err("Expected the complete Blender assembly".into());
    }
    // Skin vertices 0..8 are the source privacy box on this pinned topology.
    // Reject poses that move that box outside the nonselectable guard.
    let guard = body
        .meshes
        .iter()
        .find(|m| m.layer.starts_with("T09"))
        .and_then(|m| m.vertices.get(..8))
        .ok_or("Missing protection landmarks")?;
    if !guard.iter().copied().all(inside_guard) {
        return Err("Pose outside protected capture space".into());
    }
    let mut pages = vec![];
    let mut batch = Batch::default();
    for (k, name) in names.iter().enumerate() {
        let bit = 1 << k;
        let tint = colour(name);
        for mesh in body.meshes.iter().filter(|m| &m.layer == name) {
            let base = batch.append(
                device,
                &mut pages,
                bit,
                mesh.vertices.len(),
                3 * mesh.triangles.len(),
            )?;
            let mut normals = vec![Vec3::ZERO; mesh.vertices.len()];
            for face in &mesh.triangles {
                let [a, b, c] = face.map(|i| Vec3::from(mesh.vertices[i as usize]));
                let n = (b - a).cross(c - a);
                for &i in face {
                    normals[i as usize] += n;
                    batch.indices.push(base + i);
                }
            }
            batch.vertices.extend(
                mesh.vertices
                    .iter()
                    .zip(normals)
                    .map(|(&p, n)| vertex(p, n.try_normalize().unwrap_or(Vec3::Z), tint)),
            );
        }
        batch.flush(device, &mut pages, bit);
    }
    for h in &body.hair {
        if h.points < 2 || !h.positions.len().is_multiple_of(h.points) {
            return Err("Invalid groom".into());
        }
        let segments = h.positions.len() - h.positions.len() / h.points;
        let base = batch.append(device, &mut pages, HAIR, h.positions.len(), segments * 2)?;
        for (i, &p) in h.positions.iter().enumerate() {
            batch.vertices.push(vertex(p, Vec3::Y, [12, 8, 6, 128]));
            if i % h.points != 0 {
                let end = base + i as u32;
                batch.indices.extend([end - 1, end]);
            }
        }
    }
    batch.flush(device, &mut pages, HAIR);
    // A nonselectable cover in the pinned capture space. No underlying silhouette is
    // visible within the central waist and pelvis, even with only hair selected.
    for i in 0..8 {
        let sign = |b| if i & b == 0 { -1.0 } else { 1.0 };
        batch.vertices.push(vertex(
            [
                sign(1) * 0.238,
                if i & 2 == 0 { 0.52 } else { 1.10 },
                sign(4) * 0.24,
            ],
            Vec3::Y,
            [0; 4],
        ));
    }
    for (a, b, c) in [(1, 2, 4), (2, 4, 1), (4, 1, 2)] {
        for i in [0, c] {
            batch
                .indices
                .extend([i, i + a, i + b, i + b, i + a, i + a + b]);
        }
    }
    batch.flush(device, &mut pages, 0);
    Ok(pages)
}

pub(super) fn inside_guard([x, y, z]: [f32; 3]) -> bool {
    x.abs() < 0.238 && (0.52..1.10).contains(&y) && z.abs() < 0.24
}
