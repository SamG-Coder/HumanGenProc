//! Additional, independently decodable T09/T11 and T02 streams for the
//! exterior host. The original edit.bin and model.hgp still serve full opens.
use super::{Result, Source, compress_edit, generated, read};
use human_assembly::{editable, states};
use human_capture_codec::{Kind, OVERHEAD, Segment, decode, encode};
use std::{fs, path::Path};

// The route identifies the stream. Only the original archive members have
// a recipe header outside their capture frame.
fn delta(raw: &[u8]) -> Result<Vec<u8>> {
    Ok(encode(
        raw,
        &[Segment {
            offset: 0,
            len: raw.len(),
            kind: Kind::Correction,
        }],
    )?)
}

fn derive(root: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let mut source = Source::new(fs::File::open(root.join("model.hgp"))?)?;
    if source.comment() != generated::REVISION.as_bytes() || source.len() != 20 {
        return Err("Expected all 20 generated composition recipes".into());
    }
    let path = root.join("bake/edit.bin");
    if fs::metadata(&path)?.len() > (editable::SIZE + OVERHEAD) as u64 {
        return Err("Oversized editable recipe".into());
    }
    let (mut exterior, mut adipose) =
        editable::split_bare(&decode(&fs::read(path)?, editable::SIZE)?)?;
    let mut files = vec![
        (
            "exterior.bin".to_owned(),
            compress_edit(&exterior, editable::exterior_layout())?,
        ),
        (
            "adipose.bin".to_owned(),
            compress_edit(&adipose, editable::adipose_layout())?,
        ),
    ];
    // compress_edit has round-tripped both inputs byte-for-byte. Restore
    // those same bytes and verify both rest digests before replaying deltas.
    let body = editable::verify_split_rest(&mut exterior, &mut adipose)?;
    for percent in 13..=32 {
        let key = format!("fat/{percent}");
        let header = states::SURFACE_RECIPE_MAGIC;
        let entry = read(
            &mut source,
            &format!("{key}.bin"),
            header.len() + states::SURFACE_RECIPE_BYTES + OVERHEAD,
        )?;
        let frame = entry
            .strip_prefix(header)
            .ok_or("Expected an HGPRCP02 surface recipe")?;
        let recipe = decode(frame, states::SURFACE_RECIPE_BYTES)?;
        let (exterior, adipose) = states::split_surface_recipe(&recipe)?;
        let exterior = delta(exterior)?;
        let adipose = delta(adipose)?;

        // Rejoin the actual output frames in the original mesh order. Check
        // the exact correction words and the restored positions for both pins.
        let mut joined = decode(&adipose, states::ADIPOSE_RECIPE_BYTES)?;
        joined.extend(decode(&exterior, states::EXTERIOR_RECIPE_BYTES)?);
        if joined != recipe {
            return Err(format!("Split recipe reconstruction failed for {key}").into());
        }
        states::verify_surface_recipe(&body, &key, &mut joined)?;
        files.push((format!("exterior-{percent}.bin"), exterior));
        files.push((format!("adipose-{percent}.bin"), adipose));
    }
    Ok(files)
}

pub(super) fn install(root: &Path) -> Result<()> {
    // Derive and verify every pair before publishing even the rest files.
    let files = derive(root)?;
    let dir = root.join("bake");
    let total: usize = files.iter().map(|(_, data)| data.len()).sum();
    for (name, bytes) in files {
        fs::write(dir.join(name), bytes)?;
    }
    println!("Verified exterior and T02 streams for 21 compositions: {total} bytes");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deltas_are_independently_bounded_capture_frames() -> Result<()> {
        let source = (0..states::SURFACE_RECIPE_BYTES)
            .map(|i| (i / 12) as u8)
            .collect::<Vec<_>>();
        let (exterior, adipose) = states::split_surface_recipe(&source)?;
        let front = delta(exterior)?;
        let shell = delta(adipose)?;
        for (frame, expected, other) in [
            (front, exterior, states::ADIPOSE_RECIPE_BYTES),
            (shell, adipose, states::EXTERIOR_RECIPE_BYTES),
        ] {
            assert!(frame.starts_with(b"HGPCAP01"));
            assert_eq!(decode(&frame, expected.len())?, expected);
            assert!(decode(&frame, other).is_err());
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a private generated studio"]
    fn verifies_rest_and_all_twenty_split_presets() -> Result<()> {
        use sha2::{Digest, Sha256};
        let root = std::env::var_os("HUMAN_STUDIO_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/column-lto")
            });
        let mut files = derive(&root)?;
        assert_eq!(files.len(), 42);
        files.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let mut signature = Sha256::new();
        for (name, data) in files {
            assert!(data.starts_with(b"HGPCAP01"));
            let digest = Sha256::digest(&data);
            if !name.contains('-') {
                println!("{name} {} bytes, {digest:x}", data.len());
            }
            signature.update(name.as_bytes());
            signature.update([0]);
            signature.update(digest);
        }
        println!("Split file set {:x}", signature.finalize());
        Ok(())
    }
}
