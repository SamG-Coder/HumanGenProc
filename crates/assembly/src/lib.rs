//! Read-only import of the frame-240 assembly. All returned distances are metres.
//! Geometry remains private. Hand a verified assembly only to a protected viewport.

/// Compact public rest axes in source order for rig export and neutral pose.
// A single static avoids copying the table into every consuming Wasm crate.
pub static EXPORT_AXES: &str = include_str!(concat!(env!("OUT_DIR"), "/rig-export.csv"));

pub mod beard;
pub mod editable;
pub mod quality;
pub mod states;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::Read;

/// Use the browser's native SHA-256 for the same large contiguous inputs
/// verified by sha2 on native builds. The caller supplies the trusted pin.
#[cfg(target_arch = "wasm32")]
pub async fn browser_digest(bytes: &[u8]) -> Result<String, String> {
    use wasm_bindgen_futures::JsFuture;
    let subtle = web_sys::window()
        .ok_or("Missing window")?
        .crypto()
        .map_err(|_| "Missing browser crypto")?
        .subtle();
    let task = subtle
        .digest_with_str_and_u8_array("SHA-256", bytes)
        .map_err(|_| "Could not verify anatomy")?;
    let result = JsFuture::from(task)
        .await
        .map_err(|_| "Could not verify anatomy")?;
    let hash = js_sys::Uint8Array::new(&result).to_vec();
    let mut hex = String::with_capacity(64);
    for byte in hash {
        use std::fmt::Write;
        write!(hex, "{byte:02x}").expect("String write");
    }
    Ok(hex)
}

#[derive(Debug)]
pub struct Assembly {
    /// Optional, digest-checked Blender shader point samples for T09.
    /// Immutable rest-space samples shared by the editor and renderer palette.
    pub skin_attributes: Option<std::sync::Arc<Vec<u8>>>,
    pub tissue_attributes: Option<Vec<u8>>,
    pub render_tissue_attributes: Option<Vec<u8>>,
    pub meshes: Vec<Mesh>,
    pub hair: Vec<Hair>,
    sparse_tissues: bool,
    state_key: Option<&'static str>,
    retessellated: Vec<usize>,
    quality_applied: bool,
}

impl Assembly {
    /// Whether this pose changes render-resolution triangle indices for this mesh.
    pub fn retessellated(&self, id: usize) -> bool {
        self.retessellated.binary_search(&id).is_ok()
    }

    /// The capture applied to this assembly. None denotes the 12% rest shape.
    pub fn state_key(&self) -> Option<&'static str> {
        self.state_key
    }
}

#[derive(Clone, Debug)]
pub struct Mesh {
    /// Per-vertex unit normals in canonical space for upgraded surfaces only.
    pub normals: Vec<[f32; 3]>,
    /// Original dimensions for indexing the base material streams.
    pub original_vertices: usize,
    pub original_slots: usize,
    pub original_triangles: usize,
    pub name: String,
    pub layer: String,
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub polygon_indices: Vec<u32>,
    pub material_slots: Vec<u32>,
    pub materials: Vec<Option<String>>,
}

#[derive(Clone, Debug)]
pub struct Hair {
    pub name: String,
    /// Points per strand. Positions and radii are strand-major.
    pub points: usize,
    pub positions: Vec<[f32; 3]>,
    pub radii: Vec<f32>,
    /// Ordered vertex triples on the common skin surface.
    pub anchors: Vec<[u32; 3]>,
    pub weights: Vec<[f32; 3]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    source_sha256: String,
    mapping_sha256: String,
    data_sha256: String,
    frame: u32,
    meshes: Vec<MeshEntry>,
    hair: Vec<HairEntry>,
}

#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct MeshEntry {
    name: String,
    layer: String,
    vertices: usize,
    triangles: usize,
    polygons: usize,
    materials: Vec<Option<String>>,
    offset: usize,
}

#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct HairEntry {
    name: String,
    strands: usize,
    points: usize,
    offset: usize,
}

const MANIFEST_SHA256: &str = "2dd71cced6cf3a290a1811c14e5ecb59987b24a6699c2244ec39f8f57289c573";
const SOURCE: &str = "1fb2fa41a069888b3f5f429379d7bd1f6a44af9ea51fe9ce07330ed692ed4730";
const MAPPING: &str = "c6f13bff77d6dbba2c9859ed502d0503975dd90d07a5352a463cc60ae705ce4b";
const SKIN: &str = "Skin   |   Outer surface";

pub fn load(manifest: &str, bytes: &[u8]) -> Result<Assembly, String> {
    load_reader(manifest, bytes)
}

/// Consume the binary in order without retaining a second assembly-sized allocation.
/// Nothing is published until both SHA-256 checks and all attachment checks pass.
pub fn load_reader(manifest: &str, reader: impl Read) -> Result<Assembly, String> {
    if format!("{:x}", Sha256::digest(manifest.as_bytes())) != MANIFEST_SHA256 {
        return Err("Unrecognised assembly manifest".into());
    }
    let m: Manifest = serde_json::from_str(manifest).map_err(|e| e.to_string())?;
    if m.version != 1 || m.frame != 240 || m.source_sha256 != SOURCE || m.mapping_sha256 != MAPPING
    {
        return Err("Wrong assembly revision".into());
    }
    let sum = |f: fn(&MeshEntry) -> usize| m.meshes.iter().map(f).sum::<usize>();
    let layers = m.meshes.iter().map(|e| &e.layer).collect::<HashSet<_>>();
    if m.meshes.len() != 2164
        || layers.len() != 25
        || sum(|e| e.vertices) != 6_730_790
        || sum(|e| e.triangles) != 13_408_377
        || sum(|e| e.polygons) != 11_302_331
        || m.hair.len() != 22
        || m.hair.iter().map(|e| e.strands).sum::<usize>() != 204_380
        || m.hair.iter().map(|e| e.points * e.strands).sum::<usize>() != 1_433_542
    {
        return Err("Incomplete assembly inventory".into());
    }
    decode(m, reader)
}

struct Streams<R> {
    input: R,
    digest: Sha256,
    offset: usize,
    scratch: Vec<u8>,
}

impl<R: Read> Streams<R> {
    fn field<const N: usize, T>(
        &mut self,
        count: usize,
        convert: impl Fn([u8; N]) -> T,
    ) -> Result<Vec<T>, String> {
        let mut out = Vec::with_capacity(count);
        while out.len() < count {
            let n = (count - out.len()).min(self.scratch.len() / N);
            let block = &mut self.scratch[..n * N];
            self.input
                .read_exact(block)
                .map_err(|e| format!("Stream at byte {}: {e}", self.offset))?;
            self.digest.update(&*block);
            self.offset += block.len();
            out.extend(
                block
                    .chunks_exact(N)
                    .map(|item| convert(item.try_into().unwrap())),
            );
        }
        Ok(out)
    }

    fn positions(&mut self, count: usize) -> Result<Vec<[f32; 3]>, String> {
        let v = self.field(count, |b| {
            let [x, y, z] = triplet(b).map(f32::from_bits);
            [x, z, -y].map(|a| (f64::from(a) / 1000.) as f32)
        })?;
        if !v.iter().flatten().all(|a| a.abs() < 5.) {
            return Err("Invalid study coordinates".into());
        }
        Ok(v)
    }

    fn mesh(&mut self, e: MeshEntry) -> Result<Mesh, String> {
        if self.offset != e.offset || e.vertices == 0 || e.triangles == 0 || e.polygons == 0 {
            return Err(format!("Empty or misaligned mesh {}", e.name));
        }
        let vertices = self.positions(e.vertices)?;
        let triangles = self.field(e.triangles, triplet)?;
        let polygon_indices = self.field(e.triangles, u32::from_le_bytes)?;
        let material_slots = self.field(e.polygons, u32::from_le_bytes)?;
        if triangles
            .iter()
            .flatten()
            .any(|&i| i as usize >= vertices.len())
            || polygon_indices
                .iter()
                .any(|&i| i as usize >= material_slots.len())
            || material_slots
                .iter()
                .any(|&i| !matches!(e.materials.get(i as usize), Some(Some(_))))
        {
            return Err(format!(
                "Invalid triangle, polygon or material reference on {}",
                e.name
            ));
        }
        Ok(Mesh {
            normals: Vec::new(),
            original_vertices: e.vertices,
            original_triangles: e.triangles,
            original_slots: e.materials.len(),
            name: e.name,
            layer: e.layer,
            vertices,
            triangles,
            polygon_indices,
            material_slots,
            materials: e.materials,
        })
    }

    fn hair(
        &mut self,
        e: HairEntry,
        skin: &Mesh,
        faces: &HashSet<[u32; 3]>,
    ) -> Result<Hair, String> {
        if self.offset != e.offset || !(2..=32).contains(&e.points) {
            return Err(format!("Invalid guide layout for {}", e.name));
        }
        let count = e.points * e.strands;
        let positions = self.positions(count)?;
        let radii = self.field(count, |b| f32::from_le_bytes(b) / 1000.)?;
        if !radii.iter().all(|r| r.is_finite() && *r >= 0.) {
            return Err(format!("Invalid radius in {}", e.name));
        }
        let anchors = self.field(e.strands, triplet)?;
        let weights = self.field(e.strands, |b| triplet(b).map(f32::from_bits))?;
        for (i, (&ids, w)) in anchors.iter().zip(&weights).enumerate() {
            if !faces.contains(&ids)
                || !w.iter().all(|v| (-1e-5..=1.00001).contains(v))
                || (w.iter().sum::<f32>() - 1.).abs() > 1e-5
            {
                return Err(format!("Invalid attachment in {} at strand {i}", e.name));
            }
            let root = positions[i * e.points];
            let distance2 = (0..3)
                .map(|axis| {
                    let expected = ids
                        .iter()
                        .zip(w)
                        .map(|(&id, &weight)| {
                            f64::from(skin.vertices[id as usize][axis]) * f64::from(weight)
                        })
                        .sum::<f64>();
                    (f64::from(root[axis]) - expected).powi(2)
                })
                .sum::<f64>();
            // Frame-240 port tolerance of one micrometre, distinct from biological uncertainty.
            if distance2 > 1e-12 {
                return Err(format!("Detached root in {} at strand {i}", e.name));
            }
        }
        Ok(Hair {
            name: e.name,
            points: e.points,
            positions,
            radii,
            anchors,
            weights,
        })
    }
}

fn triplet(b: [u8; 12]) -> [u32; 3] {
    std::array::from_fn(|i| u32::from_le_bytes(b[4 * i..4 * i + 4].try_into().unwrap()))
}

fn decode(m: Manifest, reader: impl Read) -> Result<Assembly, String> {
    let mut streams = Streams {
        input: reader,
        digest: Sha256::new(),
        offset: 0,
        scratch: vec![0; 96 * 1024],
    };
    let meshes = m
        .meshes
        .into_iter()
        .map(|e| streams.mesh(e))
        .collect::<Result<Vec<_>, _>>()?;
    let skin = meshes
        .iter()
        .find(|m| m.name == SKIN)
        .ok_or("Missing skin surface")?;
    let faces = skin.triangles.iter().copied().collect();
    let hair = m
        .hair
        .into_iter()
        .map(|e| streams.hair(e, skin, &faces))
        .collect::<Result<Vec<_>, _>>()?;
    if streams.input.read(&mut [0]).map_err(|e| e.to_string())? != 0
        || format!("{:x}", streams.digest.finalize()) != m.data_sha256
    {
        return Err("Unexpected trailing bytes or corrupt assembly payload".into());
    }
    Ok(Assembly {
        skin_attributes: None,
        sparse_tissues: false,
        meshes,
        hair,
        state_key: None,
        retessellated: Vec::new(),
        quality_applied: false,
        tissue_attributes: None,
        render_tissue_attributes: None,
    })
}

#[cfg(test)]
mod tests;
