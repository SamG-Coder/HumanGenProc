//! Rest mesh and material recipe for procedural grooming. The expanded
//! layout and all 22 inventory entries stay fixed. The complete guide span
//! is zero, so the compressor can represent it with constant planes.
use super::{MAGIC, SHA256, SIZE, encode_surfaces, parse, restore_surfaces, texture};
use crate::Assembly;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::ops::Range;

const VERSION: &[u8; 8] = b"HGPEDR04";
const GUIDE_BYTES: usize = 27_841_792;
const GUIDES: Range<usize> = texture::START - GUIDE_BYTES..texture::START;
// SHA-256 of the verified HGPEDIT1 stream with precisely GUIDES zeroed.
// This pin includes the full inventory, all padding and restored float bits.
const BARE_SHA256: &str = "7ddc8a7bc991344f56fb5de9f8a81ab2cbcd673d4388fa9eae8ac0de56b2cd7d";

/// Identify the recipe header only. Use the matching decoder for validation.
pub fn is_bare(bytes: &[u8]) -> bool {
    bytes.starts_with(VERSION)
}

/// Check the complete original rest stream before discarding the guides.
/// Encode in place. Discard the buffer on error.
pub fn encode_bare(bytes: &mut [u8]) -> Result<(), String> {
    if bytes.len() != SIZE
        || !bytes.starts_with(MAGIC)
        || format!("{:x}", Sha256::digest(&*bytes)) != SHA256
    {
        return Err("Expected the verified original editable body".into());
    }
    encode_surfaces(bytes)?;
    bytes[GUIDES].fill(0);
    bytes[..VERSION.len()].copy_from_slice(VERSION);
    Ok(())
}

fn restore_bare(bytes: &mut [u8]) -> Result<(), String> {
    if bytes.len() != SIZE || !is_bare(bytes) {
        return Err("Expected the guide-free editable recipe".into());
    }
    // Do not zero the guide span here. The digest must reject modifications
    // to those bytes just as it rejects changes to any retained surface.
    restore_surfaces(bytes, true)
}

fn checked_body(bytes: &[u8], digest: &str) -> Result<Assembly, String> {
    if digest != BARE_SHA256 {
        return Err("Unrecognised guide-free editable body digest".into());
    }
    // Skip verified zeros without reading or allocating any guide arrays.
    parse::<false>(bytes[..GUIDES.start].chain(&bytes[GUIDES.end..]))
}

/// Restore in place and verify before returning the sparse body. The caller
/// must generate its groom before staging any composition. Discard on error.
pub fn decode_bare(bytes: &mut [u8]) -> Result<Assembly, String> {
    restore_bare(bytes)?;
    checked_body(bytes, &format!("{:x}", Sha256::digest(&*bytes)))
}

/// Same verification as decode_bare using the browser's native SHA-256.
#[cfg(target_arch = "wasm32")]
pub async fn decode_bare_browser(bytes: &mut [u8]) -> Result<Assembly, String> {
    restore_bare(bytes)?;
    let digest = crate::browser_digest(bytes).await?;
    checked_body(bytes, &digest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_have_separate_entry_points() {
        assert!(is_bare(VERSION));
        assert_ne!(SHA256, BARE_SHA256);
        assert!(!is_bare(&VERSION[..7]));
        for header in [MAGIC, b"HGPEDR01", b"HGPEDR02", b"HGPEDR03", b"HGPEDR05"] {
            assert!(!is_bare(header));
            let mut short = *header;
            assert!(decode_bare(&mut short).is_err());
        }
        assert!(encode_bare(&mut []).is_err());
        let mut short = *VERSION;
        assert!(decode_bare(&mut short).is_err());
    }

    #[test]
    fn wrong_pin_rejects_before_parsing() {
        for digest in [SHA256, ""] {
            let reason = checked_body(&[], digest).unwrap_err();
            assert!(reason.contains("digest"));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires the original assembly and sampled materials"]
    fn surface_round_trip_and_tamper_rejection() {
        use crate::editable::{INVENTORY, SKIN_BYTES, bake, is_sparse, layout, load, restore};
        use std::fs::{File, read, read_to_string};
        use std::time::Instant;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let mut original = Vec::with_capacity(SIZE);
        {
            let manifest = read_to_string(root.join("assembly/manifest.json")).unwrap();
            let mut body = crate::load_reader(
                &manifest,
                File::open(root.join("assembly/data.bin")).unwrap(),
            )
            .unwrap();
            body.skin_attributes = Some(read(root.join("skin/attributes.bin")).unwrap().into());
            body.tissue_attributes = Some(read(root.join("tissue/attributes.bin")).unwrap());
            assert_eq!(body.hair.len(), 22);
            let layout = layout(&body);
            let fields = &layout[4 * crate::states::PRESET_IDS.len()..];
            assert_eq!(fields[0].0, GUIDES.start);
            assert_eq!(
                fields.iter().map(|field| field.1).sum::<usize>(),
                GUIDE_BYTES
            );
            bake(&body, &mut original).unwrap();
        }
        assert_eq!(original.len(), SIZE);
        let mut packed = original.clone();
        // The original digest must cover even the bytes we intend to drop.
        packed[GUIDES.start] ^= 1;
        assert!(encode_bare(&mut packed).is_err());
        packed[GUIDES.start] ^= 1;
        assert!(decode_bare(&mut packed).is_err());
        let start = Instant::now();
        encode_bare(&mut packed).unwrap();
        println!("Guide-free encode {:?}", start.elapsed());
        assert!(is_bare(&packed));
        assert!(packed[GUIDES].iter().all(|&v| v == 0));
        assert!(restore(&mut packed).is_err());
        assert!(load(packed.as_slice()).is_err());
        assert!(decode_bare(&mut packed[..SIZE - 1]).is_err());
        // Keep compatibility with first-generation bakes, even if an encoder
        // and its decoder change in the same revision.
        assert_eq!(
            format!("{:x}", Sha256::digest(&packed)),
            "9d028485c3b89554426638b4e664f7facdd9bd20ccbcc5a48aafdee40ee34630"
        );
        let mut restored = packed.clone();
        let start = Instant::now();
        let body = decode_bare(&mut restored).unwrap();
        println!(
            "Guide-free decode, validation and parse {:?}",
            start.elapsed()
        );
        assert!(is_sparse(&body));
        assert!(body.hair.is_empty());
        assert_eq!(body.meshes.len(), 2164);
        let material = &original[GUIDES.end..];
        assert!(body.skin_attributes.as_deref().unwrap().as_slice() == &material[..SKIN_BYTES]);
        assert!(body.tissue_attributes.as_deref().unwrap() == &material[SKIN_BYTES..]);
        original[GUIDES].fill(0);
        assert!(original == restored);
        assert!(load(restored.as_slice()).is_err());
        assert!(encode_bare(&mut restored).is_err());
        drop(body);
        drop(original);
        for i in [
            0,
            MAGIC.len(),
            MAGIC.len() + INVENTORY,
            GUIDES.start,
            GUIDES.end - 1,
            GUIDES.end,
            SIZE - 1,
        ] {
            restored.copy_from_slice(&packed);
            restored[i] ^= 1;
            assert!(
                decode_bare(&mut restored).is_err(),
                "accepted change at {i}"
            );
        }
    }
}
