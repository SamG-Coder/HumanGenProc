//! Fixed-revision composition pack. Keep the entire layer inventory but only
//! store the four changing meshes, dormant groom, skin and their tissue samples.
//! The renderer owns the other layers as separate, immutable GPU pages.
//!
//! Wire layout: magic, pinned JSON inventory, mesh and hair arrays in inventory
//! order, skin bytes, packed tissue bytes. Array offsets start after the JSON.
//! Positions and radii are canonical metres. Every word is little-endian f32
//! or u32. The inventory uses JSON integers, never platform-sized binary fields.
use crate::{Assembly, Hair, HairEntry, Mesh, MeshEntry, states::PRESET_IDS};
use bytemuck::cast_slice;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};

mod bare;
mod drivers;
mod generate;
mod groom;
mod split;
mod texture;

#[cfg(target_arch = "wasm32")]
pub use bare::decode_bare_browser;
pub use bare::{decode_bare, encode_bare, is_bare};
#[cfg(target_arch = "wasm32")]
pub use split::decode_exterior_browser;
pub(crate) use split::restore_adipose;
#[cfg(not(target_arch = "wasm32"))]
pub use split::verify_split_rest;
pub use split::{
    ADIPOSE_SIZE, EXTERIOR_SIZE, EXTERIOR_TISSUE_BYTES, adipose_layout, decode_exterior,
    exterior_layout, is_exterior, split_bare,
};

/// Principal axes may point either way. The native baker uses this low
/// frequency muscle shader to choose their orientation from reference points.
#[cfg(not(target_arch = "wasm32"))]
pub fn tissue_grain(point: [f32; 3]) -> f32 {
    texture::fbm(point, 0.36, 5, 0.59)
}

/// Evaluate the five texture factors at a finite material point in millimetres.
pub fn skin_texture(p: [f32; 3]) -> [f32; 5] {
    texture::fields(p)
}

/// Generate response, lag and orbital mask from rest geometry in Blender mm.
/// Supply the right and left eye centres, and each vertex's vascular sample
/// position with its diffused arm and head weights.
pub fn predict_skin_drivers(
    points: &[[f32; 3]],
    centres: [[f32; 3]; 2],
    vascular: &[([f32; 3], [f32; 2])],
) -> Result<Vec<[f32; 3]>, String> {
    drivers::predict(points, centres, vascular)
}

const LEGACY_RECIPE: &[u8; 8] = b"HGPEDR01";
const DRIVER_RECIPE: &[u8; 8] = b"HGPEDR02";
const RECIPE: &[u8; 8] = b"HGPEDR03";
const MAGIC: &[u8; 8] = b"HGPEDIT1";
const INVENTORY: usize = 379_453;
const INVENTORY_SHA: &str = "f2b0836de1a88512f4f503c22e6cfc5703f4a30fd2c922089f0ef680cddd983f";
const SKIN_BYTES: usize = 5_927_196;
const TISSUE_BYTES: usize = 4_426_413;
pub const SIZE: usize = 59_703_130;
pub const SHA256: &str = "b059bd0d28d525a44de706077ea63337ea8ffbf6e09ef94f084ca8859573c1ef";

/// Compact tissue offsets count only the meshes with resident CPU geometry.
pub fn is_sparse(body: &Assembly) -> bool {
    body.sparse_tissues
}

fn check_inventory(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() != INVENTORY || format!("{:x}", Sha256::digest(bytes)) != INVENTORY_SHA {
        return Err("Unrecognised editable mesh or guide inventory".into());
    }
    Ok(())
}

fn check_digest(digest: Sha256) -> Result<(), String> {
    let actual = format!("{:x}", digest.finalize());
    if actual != SHA256 {
        return Err(format!("Unrecognised editable body digest {actual}"));
    }
    Ok(())
}

fn inventory(body: &Assembly) -> Result<Vec<u8>, String> {
    let mut offset = 0;
    let mut meshes = Vec::with_capacity(body.meshes.len());
    for (id, m) in body.meshes.iter().enumerate() {
        if m.original_vertices != m.vertices.len()
            || m.original_triangles != m.triangles.len()
            || m.polygon_indices.len() != m.triangles.len()
            || m.original_slots != m.materials.len()
            || !m.normals.is_empty()
        {
            return Err("Expected complete viewport geometry at rest".into());
        }
        meshes.push(MeshEntry {
            name: m.name.clone(),
            layer: m.layer.clone(),
            vertices: m.original_vertices,
            triangles: m.original_triangles,
            polygons: m.material_slots.len(),
            materials: m.materials.clone(),
            offset,
        });
        if PRESET_IDS.contains(&id) {
            offset +=
                12 * m.original_vertices + 16 * m.original_triangles + 4 * m.material_slots.len();
        }
    }
    let mut hair = Vec::with_capacity(body.hair.len());
    for g in &body.hair {
        let strands = g.anchors.len();
        if strands != g.weights.len()
            || g.radii.len() != g.positions.len()
            || strands.checked_mul(g.points) != Some(g.positions.len())
        {
            return Err("Invalid editable guide layout".into());
        }
        hair.push(HairEntry {
            name: g.name.clone(),
            strands,
            points: g.points,
            offset,
        });
        offset += 16 * g.positions.len() + 24 * strands;
    }
    let bytes = serde_json::to_vec(&(meshes, hair)).map_err(|e| e.to_string())?;
    check_inventory(&bytes)?;
    Ok(bytes)
}

enum Field {
    Triple,
    Word,
}

/// Keep the compressor's byte offsets and the writer's actual field order
/// coupled. Compression is lossless, including radii and barycentric weights.
fn arrays(body: &Assembly) -> impl Iterator<Item = (&[u8], Field)> {
    let meshes = PRESET_IDS
        .iter()
        .filter_map(|&id| body.meshes.get(id))
        .flat_map(|m| {
            [
                (cast_slice(&m.vertices), Field::Triple),
                (cast_slice(&m.triangles), Field::Word),
                (cast_slice(&m.polygon_indices), Field::Word),
                (cast_slice(&m.material_slots), Field::Word),
            ]
        });
    meshes.chain(body.hair.iter().flat_map(|g| {
        [
            (cast_slice(&g.positions), Field::Triple),
            (cast_slice(&g.radii), Field::Word),
            (cast_slice(&g.anchors), Field::Word),
            (cast_slice(&g.weights), Field::Triple),
        ]
    }))
}

/// Non-empty compression spans for the same unposed template passed to bake.
/// Tuples are absolute byte offset, byte length and whether data is f32
/// triples (positions or weights) or single 32-bit words (indices or radii).
pub fn layout(body: &Assembly) -> Vec<(usize, usize, bool)> {
    let mut offset = MAGIC.len() + INVENTORY;
    let mut ranges = Vec::new();
    for (bytes, field) in arrays(body) {
        if !bytes.is_empty() {
            ranges.push((offset, bytes.len(), matches!(field, Field::Triple)));
        }
        offset += bytes.len();
    }
    ranges
}

/// Scalar words, delta-coded triples, or exact corrections to generated XYZ.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecipeField {
    Word,
    Triple,
    Correction,
}

/// Position corrections precede the guide banks. Both the skin driver
/// corrections and the rest coordinates benefit from neighbouring deltas.
pub fn recipe_layout(body: &Assembly) -> Vec<(usize, usize, RecipeField)> {
    let mut fields: Vec<_> = layout(body)
        .into_iter()
        .map(|(start, len, triple)| {
            let field = if triple {
                RecipeField::Correction
            } else {
                RecipeField::Word
            };
            (start, len, field)
        })
        .collect();
    for i in 0..2 {
        fields.push((
            texture::START + i * texture::TRIPLES,
            texture::TRIPLES,
            RecipeField::Triple,
        ));
    }
    fields
}

// The previous recipe stores the three shader controls directly. Keep the
// driver pass between texture packing and unpacking so both versions restore
// the identical eleven fields in their original Blender vertex order.
fn transform_drivers(bytes: &mut [u8], encode: bool) -> Result<(), String> {
    let spans = &mut bytes[texture::START..texture::START + 2 * texture::TRIPLES];
    let (controls, grains) = spans.split_at_mut(texture::TRIPLES);
    drivers::transform(controls, grains, encode)
}

fn has_driver_corrections(header: &[u8]) -> Result<bool, String> {
    if header == LEGACY_RECIPE {
        Ok(false)
    } else if header == DRIVER_RECIPE || header == RECIPE {
        Ok(true)
    } else {
        Err("Unknown editable pack version".into())
    }
}

/// Encode a verified original rest capture in place. Discard on error.
pub fn encode_recipe(bytes: &mut [u8]) -> Result<(), String> {
    groom::transform(bytes, true)?;
    encode_surfaces(bytes)?;
    bytes[..8].copy_from_slice(RECIPE);
    Ok(())
}

fn encode_surfaces(bytes: &mut [u8]) -> Result<(), String> {
    generate::transform(bytes, true)?;
    texture::transform(bytes, true)?;
    transform_drivers(bytes, true)
}

/// Restore the original stream in place, accepting previous bakes as well.
/// Discard on error. Always verify the complete reconstructed digest before use.
pub fn restore(bytes: &mut [u8]) -> Result<(), String> {
    if bytes.len() != SIZE {
        return Err("Incorrect editable pack length".into());
    }
    if bytes.starts_with(MAGIC) {
        return Ok(());
    }
    let has_groom = bytes.starts_with(RECIPE);
    let drivers = has_driver_corrections(&bytes[..8])?;
    restore_surfaces(bytes, drivers)?;
    if has_groom {
        groom::transform(bytes, false)?;
    }
    Ok(())
}

fn restore_surfaces(bytes: &mut [u8], drivers: bool) -> Result<(), String> {
    if drivers {
        transform_drivers(bytes, false)?;
    }
    bytes[..8].copy_from_slice(MAGIC);
    texture::transform(bytes, false)?;
    generate::transform(bytes, false)
}

/// Bake from the original verified rest assembly, before any activation,
/// composition changes or render upgrades. Discard the output on error.
pub fn bake(body: &Assembly, out: impl Write) -> Result<(), String> {
    bake_inner(body, None, out)
}

/// Per-point response corrections followed by material-space coordinates.
/// No surface colours, cellular samples or noise fields are stored.
#[cfg(not(target_arch = "wasm32"))]
pub const SKIN_CONTROL_BYTES: usize = 2 * texture::TRIPLES;

#[cfg(not(target_arch = "wasm32"))]
pub fn skin_controls(body: &Assembly) -> Result<Vec<u8>, String> {
    // Run the same source checks as the full capture path, including exact
    // regeneration of the fat ramp, pores and all noise samples.
    let mut raw = Vec::with_capacity(SIZE);
    bake(body, &mut raw)?;
    encode_surfaces(&mut raw)?;
    Ok(raw[texture::START..texture::START + SKIN_CONTROL_BYTES].to_vec())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn bake_with_controls(body: &Assembly, controls: &[u8], out: impl Write) -> Result<(), String> {
    if controls.len() != SKIN_CONTROL_BYTES {
        return Err("Unexpected skin control count".into());
    }
    let ids = generate::retained_at_rest(body)?;
    let mut data = vec![0u8; SKIN_BYTES + TISSUE_BYTES];
    data[..SKIN_CONTROL_BYTES].copy_from_slice(controls);
    let (attrs, coords) = data[..SKIN_CONTROL_BYTES].split_at_mut(texture::TRIPLES);
    drivers::transform(attrs, coords, false)?;
    texture::apply(&mut data, &ids, false)?;
    bake_inner(body, Some(&data), out)
}

fn bake_inner(
    body: &Assembly,
    generated: Option<&[u8]>,
    mut out: impl Write,
) -> Result<(), String> {
    if body.state_key.is_some()
        || body.quality_applied
        || is_sparse(body)
        || body.meshes.len() != 2164
        || body.hair.len() != 22
    {
        return Err("An editable bake requires the full 12% rest assembly".into());
    }
    let mut digest = Sha256::new();
    let mut write = |bytes: &[u8]| -> Result<(), String> {
        out.write_all(bytes).map_err(|e| e.to_string())?;
        digest.update(bytes);
        Ok(())
    };
    write(MAGIC)?;
    write(&inventory(body)?)?;
    for (bytes, _) in arrays(body) {
        #[cfg(target_endian = "little")]
        write(bytes)?;
        #[cfg(target_endian = "big")]
        for word in bytes.chunks_exact(4) {
            write(&u32::from_ne_bytes(word.try_into().unwrap()).to_le_bytes())?;
        }
    }
    if let Some(samples) = generated {
        write(samples)?;
        return check_digest(digest);
    }
    let skin = body
        .skin_attributes
        .as_deref()
        .filter(|s| s.len() == SKIN_BYTES)
        .ok_or("Missing skin samples")?;
    let tissue = body
        .tissue_attributes
        .as_deref()
        .filter(|t| t.len() == 26_697_567)
        .ok_or("Missing tissue samples")?;
    write(skin)?;
    let mut offset = 0;
    for (id, m) in body.meshes.iter().enumerate() {
        let end = offset + 3 * m.original_vertices * m.original_slots;
        if PRESET_IDS.contains(&id) {
            write(&tissue[offset..end])?;
        }
        offset = end;
    }
    check_digest(digest)
}

struct DigestReader<R> {
    source: R,
    digest: Sha256,
}

impl<R: Read> Read for DigestReader<R> {
    fn read(&mut self, dst: &mut [u8]) -> std::io::Result<usize> {
        let n = self.source.read(dst)?;
        self.digest.update(&dst[..n]);
        Ok(n)
    }
}

struct Input<R> {
    source: R,
}

impl<R: Read> Input<R> {
    fn read(&mut self, data: &mut [u8]) -> Result<(), String> {
        self.source
            .read_exact(data)
            .map_err(|e| format!("Editable stream: {e}"))?;
        Ok(())
    }

    fn bytes(&mut self, count: usize) -> Result<Vec<u8>, String> {
        let mut data = vec![0; count];
        self.read(&mut data)?;
        Ok(data)
    }

    fn words<T: bytemuck::Pod>(&mut self, count: usize) -> Result<Vec<T>, String> {
        // The 2,160 static meshes only need their inventory entries.
        if count == 0 {
            return Ok(Vec::new());
        }
        let mut values = vec![T::zeroed(); count];
        let bytes = bytemuck::cast_slice_mut(&mut values);
        self.read(bytes)?;
        #[cfg(target_endian = "big")]
        for word in bytes.chunks_exact_mut(4) {
            word.reverse();
        }
        Ok(values)
    }
}

/// Read directly into the final arrays. The inventory digest authenticates
/// every count before allocation. The complete byte digest pins the verified
/// topology, material references, skin anchors, radii and coordinates before
/// exposing any decoded arrays to the caller.
pub fn load(input: impl Read) -> Result<Assembly, String> {
    let mut reader = DigestReader {
        source: input,
        digest: Sha256::new(),
    };
    let body = parse(&mut reader, Contents::Full)?;
    check_digest(reader.digest)?;
    Ok(body)
}

/// Validate the entire immutable, reconstructed buffer before interpreting
/// a single count. Keep the synchronous stream entry point for native callers.
#[cfg(target_arch = "wasm32")]
pub async fn load_browser(bytes: &[u8]) -> Result<Assembly, String> {
    if bytes.len() != SIZE || crate::browser_digest(bytes).await? != SHA256 {
        return Err("Unrecognised editable body digest".into());
    }
    parse(bytes, Contents::Full)
}

// Every variant retains the complete, digest-checked inventory. Only the
// verified decoders may omit the guides or the first mesh and its samples.
enum Contents {
    Full,
    Bare,
    Exterior,
}

fn parse(source: impl Read, contents: Contents) -> Result<Assembly, String> {
    let mut s = Input { source };
    let mut magic = [0; 8];
    s.read(&mut magic)?;
    if magic != *MAGIC {
        return Err("Invalid editable body header".into());
    }
    let bytes = s.bytes(INVENTORY)?;
    check_inventory(&bytes)?;
    let (entries, banks): (Vec<MeshEntry>, Vec<HairEntry>) =
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    drop(bytes);
    let (ids, tissue_bytes) = match contents {
        Contents::Full | Contents::Bare => (PRESET_IDS, TISSUE_BYTES),
        Contents::Exterior => (&PRESET_IDS[1..], EXTERIOR_TISSUE_BYTES),
    };
    let mut meshes = Vec::with_capacity(entries.len());
    for (id, e) in entries.into_iter().enumerate() {
        let resident = ids.contains(&id);
        meshes.push(Mesh {
            name: e.name,
            layer: e.layer,
            original_vertices: e.vertices,
            original_slots: e.materials.len(),
            original_triangles: e.triangles,
            materials: e.materials,
            normals: Vec::new(),
            vertices: s.words(if resident { e.vertices } else { 0 })?,
            triangles: s.words(if resident { e.triangles } else { 0 })?,
            polygon_indices: s.words(if resident { e.triangles } else { 0 })?,
            material_slots: s.words(if resident { e.polygons } else { 0 })?,
        });
    }
    let mut hair = Vec::new();
    if matches!(contents, Contents::Full) {
        hair.reserve(banks.len());
        for g in banks {
            let count = g.strands * g.points;
            hair.push(Hair {
                name: g.name,
                points: g.points,
                positions: s.words(count)?,
                radii: s.words(count)?,
                anchors: s.words(g.strands)?,
                weights: s.words(g.strands)?,
            });
        }
    }
    let skin_attributes = Some(s.bytes(SKIN_BYTES)?.into());
    let tissue_attributes = Some(s.bytes(tissue_bytes)?);
    if s.source.read(&mut [0]).map_err(|e| e.to_string())? != 0 {
        return Err("Trailing editable data".into());
    }
    Ok(Assembly {
        meshes,
        hair,
        skin_attributes,
        tissue_attributes,
        render_tissue_attributes: None,
        quality_applied: false,
        retessellated: Vec::new(),
        state_key: None,
        sparse_tissues: true,
    })
}

#[cfg(test)]
mod tests;
