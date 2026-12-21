//! Independent rest recipes for T11/T09 and the deferred T02 shells.
//! Retain only the non-generated spans of the verified HGPEDR04 recipe.
use super::{
    Contents, INVENTORY, Input, MAGIC, RecipeField, SIZE, SKIN_BYTES, TISSUE_BYTES, bare, drivers,
    generate::{self, EXCLUDED, Layer::*, RIM},
    parse, texture,
};
use crate::{Assembly, states::PRESET_IDS};
use sha2::{Digest, Sha256};

const EXTERIOR: &[u8; 8] = b"HGPEXT01";
const ADIPOSE: &[u8; 8] = b"HGPADP01";

// SHA-256 of disjoint portions of the original verified HGPEDIT1 stream.
// Exterior covers header, inventory, T11 and T09, skin and their tissue.
// Adipose covers the original T02 mesh arrays and all four tissue slots.
const EXTERIOR_SHA256: &str = "1064fd4ac301e51bf64e0988232a55e5016f7b8cf90230cec1aaccb443d30d09";
const ADIPOSE_SHA256: &str = "fb7d085a50b529a4c65822f74ac579f2f93d96dd6520814b1d95d26a989c5034";
const HEADER: usize = MAGIC.len() + INVENTORY;
const LINING_POINTS: usize = Lining.counts().0 * 12;
const SKIN_POINTS: usize = Skin.counts().0 * 12;
const SKIN_FACES: usize = Skin.counts().1 * 12;
const FAT_POINTS: usize = Adipose.counts().0 * 12;
const FAT_TISSUE: usize = Adipose.counts().0 * 4 * 3;
const EXTERIOR_MESHES: usize = 2 * Lining.bytes() + Skin.bytes();
const RESTORED_SIZE: usize = HEADER + EXTERIOR_MESHES + SKIN_BYTES + EXTERIOR_TISSUE_BYTES;
pub const EXTERIOR_TISSUE_BYTES: usize = TISSUE_BYTES - FAT_TISSUE;
pub const EXTERIOR_SIZE: usize =
    HEADER + 2 * LINING_POINTS + SKIN_POINTS + SKIN_FACES + 2 * texture::TRIPLES;
pub const ADIPOSE_SIZE: usize = ADIPOSE.len() + FAT_POINTS + EXCLUDED * 4 + RIM * 8;

/// Sparse editable body with only the inventory entry for mesh 57.
pub fn is_exterior(body: &Assembly) -> bool {
    body.sparse_tissues
        && body.meshes.get(PRESET_IDS[0]).is_some_and(|m| {
            m.vertices.is_empty()
                && m.triangles.is_empty()
                && m.polygon_indices.is_empty()
                && m.material_slots.is_empty()
                && m.normals.is_empty()
        })
}

fn spans(start: usize, fields: &[(usize, RecipeField)]) -> Vec<(usize, usize, RecipeField)> {
    let mut offset = start;
    fields
        .iter()
        .map(|&(len, kind)| {
            let span = (offset, len, kind);
            offset += len;
            span
        })
        .collect()
}

/// Corrections for both T11 grids and the T09 points followed by skin
/// triangles, driver corrections and material coordinates.
pub fn exterior_layout() -> Vec<(usize, usize, RecipeField)> {
    use RecipeField::*;
    spans(
        HEADER,
        &[
            (LINING_POINTS, Correction),
            (LINING_POINTS, Correction),
            (SKIN_POINTS, Correction),
            (SKIN_FACES, Word),
            (texture::TRIPLES, Triple),
            (texture::TRIPLES, Triple),
        ],
    )
}

/// Both T02 point corrections, the ordered exclusion mask and rim endpoints.
pub fn adipose_layout() -> Vec<(usize, usize, RecipeField)> {
    use RecipeField::*;
    spans(
        ADIPOSE.len(),
        &[
            (FAT_POINTS, Correction),
            (EXCLUDED * 4, Word),
            (RIM * 8, Word),
        ],
    )
}

/// Split an uncompressed HGPEDR04 bake. Verify the entire source, including
/// discarded fields, before using any offsets or writing either transport.
pub fn split_bare(recipe: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
    if recipe.len() != SIZE
        || !bare::is_bare(recipe)
        || format!("{:x}", Sha256::digest(recipe)) != bare::RECIPE_SHA256
    {
        return Err("Expected the verified guide-free editable recipe".into());
    }
    let mut exterior = Vec::with_capacity(EXTERIOR_SIZE);
    exterior.extend_from_slice(EXTERIOR);
    exterior.extend_from_slice(&recipe[MAGIC.len()..HEADER]);
    let left = HEADER + Adipose.bytes();
    let right = left + Lining.bytes();
    let skin = right + Lining.bytes();
    exterior.extend_from_slice(&recipe[left..left + LINING_POINTS]);
    exterior.extend_from_slice(&recipe[right..right + LINING_POINTS]);
    exterior.extend_from_slice(&recipe[skin..skin + SKIN_POINTS + SKIN_FACES]);
    exterior.extend_from_slice(&recipe[texture::START..texture::START + 2 * texture::TRIPLES]);

    let mut adipose = Vec::with_capacity(ADIPOSE_SIZE);
    adipose.extend_from_slice(ADIPOSE);
    adipose.extend_from_slice(&recipe[HEADER..HEADER + FAT_POINTS + EXCLUDED * 4]);
    let end = HEADER + FAT_POINTS + Adipose.counts().1 * 12;
    for pair in recipe[end - RIM * 24..end].chunks_exact(24) {
        adipose.extend_from_slice(&pair[..8]);
    }
    Ok((exterior, adipose))
}

fn restore_exterior(bytes: &mut [u8]) -> Result<Vec<u8>, String> {
    if bytes.len() != EXTERIOR_SIZE || !bytes.starts_with(EXTERIOR) {
        return Err("Expected the exterior rest recipe".into());
    }
    let (mesh, controls) = bytes.split_at_mut(EXTERIOR_SIZE - 2 * texture::TRIPLES);
    let (attrs, grains) = controls.split_at_mut(texture::TRIPLES);
    drivers::transform(attrs, grains, false)?;

    // Generate straight into a contiguous exterior-only stream for WebCrypto.
    // T11/T09 tissue slots are zero in this revision and covered by the pin.
    let mut restored = vec![0; RESTORED_SIZE];
    let (header, data) = restored.split_at_mut(HEADER);
    header[..MAGIC.len()].copy_from_slice(MAGIC);
    header[MAGIC.len()..].copy_from_slice(&mesh[MAGIC.len()..HEADER]);
    let (fields, samples) = data.split_at_mut(EXTERIOR_MESHES);
    let skin = &mut samples[..SKIN_BYTES];
    texture::skin_fields(skin, controls, false)?;
    let (left, rest) = fields.split_at_mut(Lining.bytes());
    let (right, surface) = rest.split_at_mut(Lining.bytes());
    let (a, rest) = mesh[HEADER..].split_at(LINING_POINTS);
    let (b, coords_and_faces) = rest.split_at(LINING_POINTS);
    left[..LINING_POINTS].copy_from_slice(a);
    right[..LINING_POINTS].copy_from_slice(b);
    surface[..SKIN_POINTS + SKIN_FACES].copy_from_slice(coords_and_faces);
    generate::restore_exterior(fields, skin)?;
    Ok(restored)
}

fn checked_exterior(bytes: &[u8], digest: &str) -> Result<Assembly, String> {
    if digest != EXTERIOR_SHA256 {
        return Err("Unrecognised exterior rest digest".into());
    }
    parse(bytes, Contents::Exterior)
}

/// Rebuild and verify the T11/T09 rest template with no T02 arrays or groom.
/// The recipe is consumed in place. Discard it even on error.
pub fn decode_exterior(bytes: &mut [u8]) -> Result<Assembly, String> {
    let restored = restore_exterior(bytes)?;
    checked_exterior(&restored, &format!("{:x}", Sha256::digest(&restored)))
}

/// Same checks as decode_exterior, using the browser's native SHA-256.
#[cfg(target_arch = "wasm32")]
pub async fn decode_exterior_browser(bytes: &mut [u8]) -> Result<Assembly, String> {
    let restored = restore_exterior(bytes)?;
    let digest = crate::browser_digest(&restored).await?;
    checked_exterior(&restored, &digest)
}

/// Install both original shells and the T02 tissue prefix in a single step.
/// A bad request must leave the verified exterior usable and retryable.
pub(crate) fn restore_adipose(rest: &mut Assembly, bytes: &mut [u8]) -> Result<(), String> {
    if bytes.len() != ADIPOSE_SIZE || !bytes.starts_with(ADIPOSE) {
        return Err("Expected the adipose rest recipe".into());
    }
    if !is_exterior(rest)
        || rest.state_key.is_some()
        || rest.quality_applied
        || rest.meshes.len() != 2164
    {
        return Err("Expected an unposed exterior rest template".into());
    }
    let original = &rest.meshes[PRESET_IDS[0]];
    let (vertices, triangles, polygons) = Adipose.counts();
    if original.original_vertices != vertices
        || original.original_triangles != triangles
        || original.original_slots != 4
        || original.materials.len() != 4
    {
        return Err("Invalid adipose rest inventory".into());
    }
    let samples = rest
        .skin_attributes
        .as_deref()
        .filter(|s| s.len() == SKIN_BYTES)
        .ok_or("Missing rest skin samples")?;
    let suffix = rest
        .tissue_attributes
        .as_deref()
        .filter(|t| t.len() == EXTERIOR_TISSUE_BYTES)
        .ok_or("Missing exterior tissue samples")?;

    let (corrections, edges) = bytes[ADIPOSE.len()..].split_at(FAT_POINTS + EXCLUDED * 4);
    let mut raw = vec![0; Adipose.bytes()];
    raw[..corrections.len()].copy_from_slice(corrections);
    let end = FAT_POINTS + triangles * 12;
    for (pair, edge) in raw[end - RIM * 24..end]
        .chunks_exact_mut(24)
        .zip(edges.chunks_exact(8))
    {
        pair[..8].copy_from_slice(edge);
    }
    let ids = generate::restore_adipose(&mut raw, &rest.meshes[PRESET_IDS[3]])?;
    let mut tissue = vec![0; TISSUE_BYTES];
    tissue[FAT_TISSUE..].copy_from_slice(suffix);
    texture::adipose(samples.as_chunks::<44>().0, &mut tissue, &ids, false)?;
    let mut digest = Sha256::new();
    digest.update(&raw);
    digest.update(&tissue[..FAT_TISSUE]);
    if format!("{:x}", digest.finalize()) != ADIPOSE_SHA256 {
        return Err("Unrecognised adipose rest digest".into());
    }

    let mut s = Input {
        source: raw.as_slice(),
    };
    rest.meshes[PRESET_IDS[0]] = crate::Mesh {
        vertices: s.words(vertices)?,
        triangles: s.words(triangles)?,
        polygon_indices: s.words(triangles)?,
        material_slots: s.words(polygons)?,
        ..original.clone()
    };
    rest.tissue_attributes = Some(tissue);
    Ok(())
}

/// Verify the two generated recipes as they will be reconstructed at runtime.
/// A caller staging the resulting rest template must supply its own groom.
#[cfg(not(target_arch = "wasm32"))]
pub fn verify_split_rest(exterior: &mut [u8], adipose: &mut [u8]) -> Result<Assembly, String> {
    let mut rest = decode_exterior(exterior)?;
    restore_adipose(&mut rest, adipose)?;
    Ok(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_layouts_cover_only_the_retained_fields() {
        use RecipeField::*;
        assert_eq!(RESTORED_SIZE, 14_828_094);
        assert_eq!(EXTERIOR_TISSUE_BYTES, 2 * 3276 * 3 + 134_709 * 9);
        assert_eq!(EXTERIOR_SIZE, 8_533_749);
        assert_eq!(ADIPOSE_SIZE, 3_206_624);
        let ranges = exterior_layout();
        assert_eq!(
            ranges.iter().map(|r| r.2).collect::<Vec<_>>(),
            [Correction, Correction, Correction, Word, Triple, Triple]
        );
        assert_eq!(ranges[0].0, HEADER);
        assert_eq!(adipose_layout()[0].0, ADIPOSE.len());
        for (layout, size) in [(ranges, EXTERIOR_SIZE), (adipose_layout(), ADIPOSE_SIZE)] {
            let mut next = layout[0].0;
            for (start, len, field) in layout {
                assert_eq!(start, next);
                assert_ne!(len, 0);
                assert_eq!(len % if field == Word { 4 } else { 12 }, 0);
                next += len;
            }
            assert_eq!(next, size);
        }
    }

    #[test]
    fn cross_version_and_truncated_inputs_are_rejected_before_parsing() {
        for header in [MAGIC, b"HGPEDR04", EXTERIOR, ADIPOSE] {
            assert!(split_bare(header).is_err());
            let mut short = *header;
            assert!(decode_exterior(&mut short).is_err());
        }
        let mut wrong = vec![0; EXTERIOR_SIZE];
        wrong[..8].copy_from_slice(ADIPOSE);
        assert!(decode_exterior(&mut wrong).unwrap_err().contains("recipe"));
        assert!(
            checked_exterior(&[], ADIPOSE_SHA256)
                .unwrap_err()
                .contains("digest")
        );
    }
}
