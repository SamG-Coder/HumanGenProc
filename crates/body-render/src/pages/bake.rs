//! Device-ready static surfaces. The manifest is pinned by the host, then
//! each file is independently authenticated before allocating a GPU buffer.
//! The editable skin, fat, ocular lining, ribbons and garment remain live.
use super::{Page, fields, layer_names, preset_layer};
use crate::{Lod, Renderer};
use glam::Vec3;
use human_assembly::{Assembly, editable};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use wgpu::{self as gpu, util::DeviceExt};

#[cfg(feature = "generated")]
mod generated;
mod shader;
#[cfg(not(target_arch = "wasm32"))]
mod writer;
#[cfg(not(target_arch = "wasm32"))]
pub use writer::{bake_static, bake_with_fields};

const MAX_CHUNK: usize = 16 * 1024 * 1024;
const MAX_VERTICES: usize = 1 << 16;
const VERSION: u32 = 1;
const SURFACE_VERSION: u32 = 2;
const PROCEDURAL_VERSION: u32 = 3;

// Exact manifests from the native renderer. They cover per-file hashes,
// page bounds, draw order, inventory and material pass assignment.
pub const FULL_SHA256: &str = "f4dcc5d2193a0ccf1965c72a4d56f4fc0cff9094944837266a11c6bfb6bcff61";
pub const VIEWPORT_SHA256: &str =
    "3d82cf2a4c40667dfe29bd8b6b7aa12598e5ee15792a69282efaaa80149672b6";

const REFERENCE_FULL: &str = "eef09bc13ea4210d2cd2a5e4c7864b2cdbd46a3ff7adde5f49b22394c813b289";
const REFERENCE_VIEWPORT: &str = "586d7afde077231f5f0021b95a325579d52fb2c353f40c37b44d69a6374df1e3";

const SHADER_FULL: &str = "bcde4d7d24dc31ac3bd31b11aa196ed10a7a4862fb5ee0f9848dc76991c0ded3";
const SHADER_VIEWPORT: &str = "8bc346006c590343847e71013f88393a7cd998768d4ae50f0549810edeb78cc1";

const CALIBRATED_FULL: &str = "746776dac8f2b1d19aeb7c2814b2db33e14af258252b819ced03475436e227c0";
const CALIBRATED_VIEWPORT: &str =
    "aaa643caed2d27edeeebf07aec576bbbef5dbf5abc6026edcb14d6049440ac64";

const FITTED_FULL: &str = "41db0384122479a99a953c2189e9d5a519401cc2e3ae09c83da128e4cac20daf";
const FITTED_VIEWPORT: &str = "5ada6ff1596e025b2bb118857222012ee96d9f76b455545d592659e9294c56b9";

fn name(lod: Lod) -> &'static str {
    match lod {
        Lod::Full => "full",
        Lod::Viewport => "viewport",
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Inventory {
    layers: Vec<Layer>,
    regions: usize,
    strands: usize,
    points: usize,
    geometry_bytes: u64,
    upgraded: usize,
    sampled_skin: bool,
    sampled_tissues: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    name: String,
    meshes: usize,
    vertices: usize,
    triangles: usize,
}

impl Layer {
    // The split exterior retains the pinned inventory entry for T02, but
    // none of its geometry or samples. Its later payload has its own digest.
    fn deferred_adipose(&self, body: &Assembly) -> bool {
        self.meshes == 1
            && self.name == "T02   Adipose"
            && editable::is_exterior(body)
            && body.meshes.get(57).is_some_and(|mesh| {
                mesh.layer == self.name
                    && mesh.name == "Adipose   |   Subcutaneous envelope"
                    && mesh.original_vertices == self.vertices
                    && mesh.original_triangles == self.triangles
                    && mesh.original_slots == 4
                    && mesh.materials.len() == mesh.original_slots
            })
            && body
                .tissue_attributes
                .as_ref()
                .is_some_and(|samples| samples.len() == editable::EXTERIOR_TISSUE_BYTES)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Draw {
    layer: usize,
    transparent: bool,
    vertices: usize,
    triangles: usize,
    bounds: [[f32; 3]; 2],
}

impl Draw {
    fn size(&self) -> usize {
        // Each page is packed vertices followed by u16 triangle indices.
        // A final unused halfword keeps the next draw four-byte aligned.
        self.vertices * 24 + (self.triangles * 6).next_multiple_of(4)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Chunk {
    bytes: usize,
    sha256: String,
    pages: Vec<Draw>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    lod: String,
    inventory: Inventory,
    chunks: Vec<Chunk>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    editable: Vec<fields::Corrections>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    frames: Vec<shader::Frame>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    scalp: Vec<f32>,
}

/// A checked description of a specific source detail level. Callers pin the
/// exact JSON bytes separately. Never deserialize an unpinned asset pack.
pub struct BakeManifest(Document);

impl BakeManifest {
    // Reverse only the page order. The indices inside each page keep the
    // writer's source order. Count even unloaded or frustum-culled pages.
    fn layer_index(&self, chunk: usize, page: usize) -> u32 {
        let draw = &self.0.chunks[chunk].pages[page];
        self.0.chunks[chunk..]
            .iter()
            .enumerate()
            .flat_map(|(i, c)| c.pages.iter().skip(if i == 0 { page + 1 } else { 0 }))
            .filter(|p| p.layer == draw.layer)
            .map(|p| 3 * p.triangles as u32)
            .sum()
    }

    /// Projection shared by the editable renderer and registered surface codec.
    pub fn scalp(&self) -> Result<Option<human_procedural::scalp::Scalp>, String> {
        if self.0.scalp.is_empty() {
            return Ok(None);
        }
        if self.0.version != PROCEDURAL_VERSION {
            return Err("Unexpected scalp registration in legacy manifest".into());
        }
        human_procedural::scalp::Scalp::from_coefficients(&self.0.scalp).map(Some)
    }

    pub fn verified(raw: &str, lod: Lod) -> Result<Self, String> {
        let allowed = match lod {
            Lod::Full => [
                FULL_SHA256,
                REFERENCE_FULL,
                SHADER_FULL,
                CALIBRATED_FULL,
                FITTED_FULL,
            ],
            Lod::Viewport => [
                VIEWPORT_SHA256,
                REFERENCE_VIEWPORT,
                SHADER_VIEWPORT,
                CALIBRATED_VIEWPORT,
                FITTED_VIEWPORT,
            ],
        };
        let digest = format!("{:x}", Sha256::digest(raw.as_bytes()));
        if !allowed.contains(&digest.as_str()) {
            return Err("The baked model and application versions differ.".into());
        }
        Self::parse(raw, lod)
    }

    pub fn parse(raw: &str, lod: Lod) -> Result<Self, String> {
        if raw.len() > 512 * 1024 {
            return Err("Oversized static manifest".into());
        }
        let doc: Document = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let inventory = &doc.inventory;
        let (vertices, triangles, upgraded) = lod.topology();
        if !matches!(doc.version, VERSION | SURFACE_VERSION | PROCEDURAL_VERSION)
            || doc.lod != name(lod)
            || !inventory.sampled_skin
            || inventory.sampled_tissues != (doc.version != PROCEDURAL_VERSION)
            || inventory.upgraded != upgraded
            || inventory.regions != 22
            || inventory.strands != 204_380
            || inventory.points != 1_433_542
            || inventory.layers.len() != 25
            || !(1..=128).contains(&doc.chunks.len())
        {
            return Err("Wrong static geometry revision or inventory".into());
        }
        if doc.version == PROCEDURAL_VERSION {
            if !shader::validate(&doc.frames) {
                return Err("Wrong tissue frame inventory".into());
            }
        } else if !doc.frames.is_empty() {
            return Err("Unexpected tissue frames".into());
        }
        if doc.version != VERSION {
            fields::validate(&doc.editable)?;
        } else if !doc.editable.is_empty() {
            return Err("Unexpected legacy surface fields".into());
        }
        let layers = &inventory.layers;
        let mut totals = [0u64; 3];
        let mut remaining = [0usize; 25];
        for (i, layer) in layers.iter().enumerate() {
            if layer.name.is_empty()
                || (i > 0 && layer.name <= layers[i - 1].name)
                || !(1..=2164).contains(&layer.meshes)
                || !(1..=vertices).contains(&layer.vertices)
                || !(1..=triangles).contains(&layer.triangles)
            {
                return Err("Invalid layer inventory".into());
            }
            totals[0] += layer.meshes as u64;
            totals[1] += layer.vertices as u64;
            totals[2] += layer.triangles as u64;
            if !preset_layer(&layer.name) {
                remaining[i] = layer.triangles;
            }
        }
        if totals != [2164, vertices as u64, triangles as u64] {
            return Err("Inconsistent static topology".into());
        }
        let mut previous = 0;
        let mut static_bytes = 0;
        for chunk in &doc.chunks {
            if !(1..=MAX_CHUNK).contains(&chunk.bytes)
                || chunk.pages.is_empty()
                || chunk.sha256.len() != 64
                || !chunk.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err("Malformed static chunk".into());
            }
            let mut bytes = chunk.bytes;
            for p in &chunk.pages {
                if p.layer >= layers.len()
                    || p.layer < previous
                    || !(1..=MAX_VERTICES).contains(&p.vertices)
                    || !(1..=MAX_CHUNK / 6).contains(&p.triangles)
                    || (0..3).any(|i| p.bounds[0][i] > p.bounds[1][i])
                    || p.bounds.iter().flatten().any(|v| !(-5.0..=5.0).contains(v))
                {
                    return Err("Malformed static page".into());
                }
                bytes = bytes.checked_sub(p.size()).ok_or("Truncated static page")?;
                remaining[p.layer] = remaining[p.layer]
                    .checked_sub(p.triangles)
                    .ok_or("Unexpected static triangles")?;
                previous = p.layer;
            }
            if bytes != 0 {
                return Err("Trailing static bytes".into());
            }
            static_bytes += chunk.bytes as u64;
        }
        if remaining != [0; 25] || inventory.geometry_bytes <= static_bytes {
            return Err("Incomplete static geometry".into());
        }
        let manifest = Self(doc);
        manifest.scalp()?;
        Ok(manifest)
    }

    pub(crate) fn take_edits(&mut self) -> Vec<fields::Corrections> {
        std::mem::take(&mut self.0.editable)
    }

    pub fn procedural(&self) -> bool {
        self.0.version == PROCEDURAL_VERSION
    }

    pub fn inventory(&self) -> serde_json::Value {
        serde_json::to_value(&self.0.inventory).expect("serializable inventory")
    }

    pub fn count(&self) -> usize {
        self.0.chunks.len()
    }

    pub fn size(&self, i: usize) -> usize {
        self.0.chunks.get(i).map_or(0, |chunk| chunk.bytes)
    }

    pub fn chunk_sha256(&self, i: usize) -> Option<&str> {
        self.0.chunks.get(i).map(|chunk| chunk.sha256.as_str())
    }

    /// Ranges of interleaved GPU vertices and triangle indices in one baked
    /// file. Padding is excluded and remains literal during compression.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn byte_ranges(
        &self,
        i: usize,
    ) -> impl Iterator<Item = (std::ops::Range<usize>, std::ops::Range<usize>)> + '_ {
        self.0
            .chunks
            .get(i)
            .into_iter()
            .flat_map(|c| &c.pages)
            .scan(0, |offset, p| {
                let start = *offset;
                let indices = start + p.vertices * 24;
                *offset += p.size();
                Some((start..indices, indices..indices + p.triangles * 6))
            })
    }

    pub fn chunk_mask(&self, i: usize) -> u32 {
        self.0
            .chunks
            .get(i)
            .map_or(0, |c| c.pages.iter().fold(0, |bits, p| bits | 1 << p.layer))
    }

    pub(crate) fn begin(self, body: &Assembly) -> Result<Stream, String> {
        self.begin_stream(body, false)
    }

    pub(crate) fn begin_lazy(self, body: &Assembly) -> Result<Stream, String> {
        self.begin_stream(body, true)
    }

    fn begin_stream(self, body: &Assembly, lazy: bool) -> Result<Stream, String> {
        let names = layer_names(body);
        if body.skin_attributes.is_none()
            || body.tissue_attributes.is_none()
            || names
                .iter()
                .ne(self.0.inventory.layers.iter().map(|layer| &layer.name))
        {
            return Err("Static and editable assemblies do not match".into());
        }
        for (index, layer) in self.0.inventory.layers.iter().enumerate() {
            let group = body.meshes.iter().filter(|m| m.layer == layer.name);
            if group.clone().count() != layer.meshes {
                return Err("Incorrect editable layer inventory".into());
            }
            if !preset_layer(&layer.name) || (lazy && index == 12 && layer.deferred_adipose(body)) {
                continue;
            }
            if group.clone().map(|m| m.vertices.len()).sum::<usize>() != layer.vertices
                || group.map(|m| m.triangles.len()).sum::<usize>() != layer.triangles
            {
                return Err("Incorrect editable layer geometry".into());
            }
        }
        Ok(Stream {
            manifest: self,
            shader: None,
            next: 0,
            resident: None,
        })
    }
}

pub(crate) struct Stream {
    pub(super) manifest: BakeManifest,
    shader: Option<shader::Shader>,
    next: usize,
    // None keeps the strict, sequential loader. In lazy mode next is the
    // first missing file, even when later files are already on the GPU.
    resident: Option<Vec<bool>>,
}

impl Stream {
    fn accepts(&self, first: usize, count: usize) -> bool {
        if count == 0 || count > self.manifest.count().saturating_sub(first) {
            return false;
        }
        match &self.resident {
            None => first == self.next,
            Some(loaded) => !loaded[first..first + count].contains(&true),
        }
    }

    // Publish a complete verified file or generated group. Stable ordering
    // preserves overlaps within each file, including translucent draws.
    fn commit(&mut self, pages: &mut [Page], first: usize, count: usize) {
        if let Some(loaded) = &mut self.resident {
            loaded[first..first + count].fill(true);
            while loaded.get(self.next) == Some(&true) {
                self.next += 1;
            }
            order_pages(pages);
        } else {
            self.next += count;
        }
    }
}

pub(super) fn order_pages(pages: &mut [Page]) {
    // The reverse draw traversal must always encounter the garment first.
    pages.sort_by_key(|p| {
        let layer = if p.bit == 0 { u32::MAX } else { p.bit };
        (layer, p.baked.as_ref().map_or(0, |s| s.chunk))
    });
}

/// The digest and its exact bytes travel together until the active manifest
/// authenticates them. No renderer borrow is needed while hashing.
pub struct PreparedBake {
    index: usize,
    bytes: Vec<u8>,
    digest: String,
}

/// All slices of a chunk share one GPU allocation. The offsets are in bytes.
#[derive(Clone)]
pub(crate) struct Slice {
    chunk: usize,
    pub first_index: u32,
    pub full: bool,
    pub start: u64,
    pub indices: u64,
    pub end: u64,
    center: Vec3,
    extent: Vec3,
}

impl Slice {
    /// Project the entire box onto the orthographic screen axes, using the
    /// final camera after pan, scale and aspect adjustment. Expand by 0.1 mm
    /// and a clip-space tolerance to retain edge samples under f32 rounding.
    #[cfg(test)]
    pub(crate) fn visible(&self, camera: &[[f32; 4]; 4]) -> bool {
        self.visible_with_margin(camera, 0.)
    }

    pub(crate) fn visible_with_margin(&self, camera: &[[f32; 4]; 4], margin: f32) -> bool {
        let offset = self.center - Vec3::from_slice(&camera[3]);
        camera[..2].iter().all(|axis| {
            let dir = Vec3::from_slice(axis);
            let near = offset.dot(dir).abs() - self.extent.dot(dir.abs()) - margin;
            near * axis[3].abs() <= 1.001
        })
    }
}

impl Renderer {
    pub(crate) fn require_ready(&self) -> Result<(), String> {
        if self.loading.as_ref().is_some_and(|s| s.resident.is_none()) {
            return Err("Static geometry is still loading".into());
        }
        Ok(())
    }

    /// Allow draws and edits on a fresh baked renderer before static anatomy
    /// arrives. Each verified file or generated layer may arrive once in any
    /// order. Finishing still requires the complete manifest.
    pub fn enable_lazy(&mut self) -> Result<(), String> {
        let stream = self
            .loading
            .as_mut()
            .ok_or("No static upload in progress")?;
        if stream.next != 0 || stream.resident.is_some() {
            return Err("Lazy loading requires a fresh static stream".into());
        }
        stream.resident = Some(vec![false; stream.manifest.count()]);
        Ok(())
    }

    /// Whether this file has been published, including as part of a group.
    pub fn baked_resident(&self, i: usize) -> bool {
        if let Some(stream) = &self.loading {
            return stream
                .resident
                .as_ref()
                .map_or(i < stream.next, |loaded| loaded.get(i) == Some(&true));
        }
        self.pages
            .iter()
            .any(|p| p.baked.as_ref().is_some_and(|s| s.chunk == i))
    }

    /// Hash an owned file without locking the editor across a browser await.
    pub async fn prepare_baked(index: usize, bytes: Vec<u8>) -> Result<PreparedBake, String> {
        if !(1..=MAX_CHUNK).contains(&bytes.len()) {
            return Err("Invalid static chunk size".into());
        }
        #[cfg(target_arch = "wasm32")]
        let digest = human_assembly::browser_digest(&bytes).await?;
        #[cfg(not(target_arch = "wasm32"))]
        let digest = format!("{:x}", Sha256::digest(&bytes));
        Ok(PreparedBake {
            index,
            bytes,
            digest,
        })
    }

    /// Authenticate against this renderer before allocating a GPU buffer.
    pub fn upload_prepared(&mut self, file: PreparedBake) -> Result<(), String> {
        self.upload_checked(file.index, &file.bytes, &file.digest)
    }

    /// Submit one file. A failed digest does not advance the cursor.
    /// No decoded CPU copy is kept after the upload.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn upload_baked(&mut self, i: usize, bytes: &[u8]) -> Result<(), String> {
        self.upload_checked(i, bytes, &format!("{:x}", Sha256::digest(bytes)))
    }

    /// Run the same pinned hash in the browser's native digest implementation.
    /// Never block the main thread on a 16 MiB scalar WebAssembly hash.
    #[cfg(target_arch = "wasm32")]
    pub async fn upload_baked(&mut self, i: usize, bytes: &[u8]) -> Result<(), String> {
        let hex = human_assembly::browser_digest(bytes).await?;
        self.upload_checked(i, bytes, &hex)
    }

    fn upload_checked(&mut self, i: usize, bytes: &[u8], digest: &str) -> Result<(), String> {
        let stream = self
            .loading
            .as_mut()
            .ok_or("No static upload in progress")?;
        let chunk = stream
            .manifest
            .0
            .chunks
            .get(i)
            .ok_or("Unexpected static chunk")?;
        if !stream.accepts(i, 1) || bytes.len() != chunk.bytes || digest != chunk.sha256 {
            return Err(format!("Invalid or out-of-order static chunk {i}"));
        }
        // Dispatch only on tissue chunks. Ocular classes in the mixed
        // neural layer are passed through without modification.
        let synthesize = stream.manifest.procedural()
            && chunk
                .pages
                .iter()
                .any(|p| matches!(p.layer, 11 | 13..=18 | 20));
        let mut usage = super::page_usage(gpu::BufferUsages::VERTEX | gpu::BufferUsages::INDEX);
        if synthesize {
            usage |= gpu::BufferUsages::STORAGE;
        }
        let buffer = self
            .device
            .create_buffer_init(&gpu::util::BufferInitDescriptor {
                label: Some("Static anatomy"),
                usage,
                contents: bytes,
            });
        if synthesize {
            let shader = stream.shader.get_or_insert_with(|| {
                shader::Shader::new(&self.device, &stream.manifest.0.frames)
            });
            shader.shade(&self.device, &self.queue, &buffer, chunk);
        }
        let mut start = 0;
        for (page, p) in chunk.pages.iter().enumerate() {
            let end = start + p.size() as u64;
            let [lo, hi] = p.bounds.map(Vec3::from);
            self.pages.push(Page {
                head_visible: hi.y >= super::HEAD_MIN,
                head_indices: None,
                fibre: None,
                walk_roots: None,
                vertex: buffer.clone(),
                index: buffer.clone(),
                index_format: gpu::IndexFormat::Uint16,
                count: (p.triangles * 3) as u32,
                bit: 1 << p.layer,
                transparent: p.transparent,
                baked: Some(Slice {
                    chunk: i,
                    first_index: stream.manifest.layer_index(i, page),
                    full: stream.manifest.0.lod == "full",
                    start,
                    indices: start + (p.vertices * 24) as u64,
                    end,
                    center: (hi + lo) * 0.5,
                    extent: (hi - lo) * 0.5 + Vec3::splat(0.0001),
                }),
            });
            start = end;
        }
        stream.commit(&mut self.pages, i, 1);
        Ok(())
    }

    pub fn finish_baked(&mut self) -> Result<(), String> {
        let stream = self
            .loading
            .as_ref()
            .ok_or("No static upload in progress")?;
        if stream.next != stream.manifest.count() {
            return Err("Incomplete static upload".into());
        }
        if stream.resident.is_none() {
            order_pages(&mut self.pages);
        }
        self.loading = None;
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
