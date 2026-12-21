//! Derive a shared exterior eye file from the authenticated T07 pages.
//! Neither source manifest nor any original geometry file is rewritten.
use super::{BakeManifest, ControlPoints, Lod, Result, decode, encode_pages};
use sha2::{Digest, Sha256};
use std::{fs, ops::Range, path::Path};

#[derive(Default, PartialEq)]
struct Eyes {
    bytes: Vec<u8>,
    pages: Vec<(Range<usize>, Range<usize>)>,
}

impl Eyes {
    // Preserve original vertex order, packed normals, material parameters,
    // draw boundaries and triangle order. Only local index numbers change.
    fn append(&mut self, vertices: &[u8], indices: &[u8]) -> Result<()> {
        let start = self.bytes.len();
        let (rows, tail) = vertices.as_chunks::<24>();
        let (faces, remainder) = indices.as_chunks::<6>();
        if !tail.is_empty() || !remainder.is_empty() {
            return Err("Misaligned optical input".into());
        }
        let mut remap = vec![None; rows.len()];
        for (row, slot) in rows.iter().zip(&mut remap) {
            // Cornea, iris, sclera and retina. Clear media (9) are discarded
            // by the shader. The conjunctiva and lining render separately.
            if matches!(row[19], 2 | 3 | 4 | 6) {
                *slot = Some(u16::try_from((self.bytes.len() - start) / 24)?);
                self.bytes.extend_from_slice(row);
            }
        }
        let split = self.bytes.len();
        if start == split {
            return Ok(());
        }
        for face in faces {
            let ids = [0, 2, 4].map(|i| u16::from_le_bytes([face[i], face[i + 1]]) as usize);
            if ids.iter().any(|&id| id >= rows.len()) {
                return Err("Invalid optical index".into());
            }
            let mapped = ids.map(|id| remap[id]);
            if mapped == [None; 3] {
                continue;
            }
            if !ids.iter().all(|&id| rows[id][19] == rows[ids[0]][19]) {
                return Err("Triangle crosses optical material boundary".into());
            }
            for index in mapped {
                self.bytes
                    .extend_from_slice(&index.ok_or("Missing optical vertex")?.to_le_bytes());
            }
        }
        self.pages.push((start..split, split..self.bytes.len()));
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        Ok(())
    }
}

fn read_page(dir: &Path, name: &str, size: usize) -> Result<Vec<u8>> {
    let path = dir.join(name);
    if fs::metadata(&path)?.len() > (size + human_capture_codec::OVERHEAD) as u64 {
        return Err(format!("Oversized {name}").into());
    }
    Ok(fs::read(path)?)
}

fn extract(dir: &Path, manifest: &BakeManifest, full: Option<&BakeManifest>) -> Result<Eyes> {
    let level = if full.is_some() { "viewport" } else { "full" };
    let mut eyes = Eyes::default();
    for i in (0..manifest.count()).filter(|&i| manifest.chunk_mask(i) == 1 << 17) {
        let hash = manifest.chunk_sha256(i).ok_or("Missing T07 hash")?;
        let size = manifest.size(i);
        let name = format!("{level}-{i:03}.bin");
        let mut encoded = read_page(dir, &name, size)?;
        if let Some(full) = full
            && encoded.len() == 12
        {
            // Resolve only the alias derived from both trusted manifests.
            // Never open a file path supplied by the alias itself.
            let j = (0..full.count())
                .find(|&j| full.chunk_sha256(j) == Some(hash))
                .ok_or("Unknown shared T07 page")?;
            let target = format!("full-{j:03}.bin");
            if encoded != target.as_bytes() {
                return Err(format!("Invalid shared page {name}").into());
            }
            encoded = read_page(dir, &target, size)?;
        }
        // T07 has no registered subdivision controls or scalp predictor.
        let raw = decode(&encoded, size)?;
        if format!("{:x}", Sha256::digest(&raw)) != hash {
            return Err(format!("Mismatched T07 geometry in {name}").into());
        }
        for (vertices, indices) in manifest.byte_ranges(i) {
            eyes.append(&raw[vertices], &raw[indices])?;
        }
    }
    manifest.verify_eyes(&eyes.bytes)?;
    Ok(eyes)
}

fn derive(dir: &Path) -> Result<Vec<u8>> {
    let full = BakeManifest::verified(&fs::read_to_string(dir.join("full.json"))?, Lod::Full)?;
    let viewport = BakeManifest::verified(
        &fs::read_to_string(dir.join("viewport.json"))?,
        Lod::Viewport,
    )?;
    let eyes = extract(dir, &full, None)?;
    if eyes != extract(dir, &viewport, Some(&full))? {
        return Err("Optical geometry differs between detail levels".into());
    }
    let (encoded, _) = encode_pages(&eyes.bytes, eyes.pages, &ControlPoints::new(), false)?;
    if decode(&encoded, eyes.bytes.len())? != eyes.bytes {
        return Err("Optical geometry reconstruction failed".into());
    }
    Ok(encoded)
}

pub(super) fn install(dir: &Path) -> Result<()> {
    let encoded = derive(dir)?;
    println!("Shared optical geometry: {} bytes", encoded.len());
    fs::write(dir.join("eyes.bin"), encoded)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use human_body_render::Renderer;

    fn vertices(classes: &[u8]) -> Vec<u8> {
        classes
            .iter()
            .enumerate()
            .flat_map(|(i, &class)| {
                let mut row = [i as u8; 24];
                row[19] = class;
                row
            })
            .collect()
    }

    #[test]
    fn retains_packed_corners_winding_and_draw_order() -> Result<()> {
        let mut eyes = Eyes::default();
        for class in [2, 3, 4, 6] {
            let rows = vertices(&[17, class, 9, class, 5, class, class]);
            let triangles = [6, 3, 5, 0, 2, 4, 1, 5, 3].map(u16::to_le_bytes);
            eyes.append(&rows, triangles.as_flattened())?;
            let (v, t) = eyes.pages.last().unwrap();
            let expected: Vec<u8> = [1, 3, 5, 6]
                .into_iter()
                .flat_map(|i| rows[i * 24..i * 24 + 24].iter().copied())
                .collect();
            assert_eq!(eyes.bytes[v.clone()], expected);
            assert_eq!(
                &eyes.bytes[t.clone()],
                [3, 1, 2, 0, 2, 1].map(u16::to_le_bytes).as_flattened()
            );
        }
        eyes.append(&vertices(&[9, 9, 9]), &[0, 0, 1, 0, 2, 0])?;
        assert_eq!(eyes.pages.len(), 4);
        assert_eq!(eyes.bytes.len(), 4 * (24 * 4 + 6 * 2));
        Ok(())
    }

    #[test]
    fn rejects_cross_material_and_invalid_faces() {
        let face = [0, 0, 1, 0, 2, 0];
        for classes in [&[3, 3, 9][..], &[6, 4, 4], &[4, 4]] {
            assert!(Eyes::default().append(&vertices(classes), &face).is_err());
        }
    }

    #[test]
    #[ignore = "requires a private compressed studio"]
    fn both_detail_levels_match_the_pinned_eye_stream() -> Result<()> {
        let root = std::env::var_os("HUMAN_STUDIO_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/column-lto")
            })
            .join("bake");
        let mut raw = decode(&derive(&root)?, Renderer::EYES_BYTES)?;
        for (name, lod) in [("full", Lod::Full), ("viewport", Lod::Viewport)] {
            let manifest = BakeManifest::verified(
                &fs::read_to_string(root.join(format!("{name}.json")))?,
                lod,
            )?;
            manifest.verify_eyes(&raw)?;
            assert!(manifest.verify_eyes(&raw[1..]).is_err());
            raw[0] ^= 1;
            assert!(manifest.verify_eyes(&raw).is_err());
            raw[0] ^= 1;
        }
        Ok(())
    }
}
