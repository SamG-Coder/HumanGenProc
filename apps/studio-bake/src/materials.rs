//! Convert a verified source pack once. Later bakes can run with no captured
//! tissue colours or skin noise arrays, including on machines without Blender.
use super::{Result, Source, compressed, read, verified};
use human_assembly::{Assembly, editable, load_reader};
use human_body_render::SurfaceFields;
use human_capture_codec::{Kind, OVERHEAD, Segment, decode};
use sha2::{Digest, Sha256};
use std::{fs::File, io::Write, path::Path};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

pub(super) const REVISION: &str = "HumanGenProc/MaterialControls1";
const NAME: &str = "materials/controls.bin";
const SIGNS: usize = 2164;
const SIZE: usize = editable::SKIN_CONTROL_BYTES + SIGNS;
const DIGEST: &str = "688bbbde1809ec6719dffc61e351c7af864c904ce027d1186789abe934bf86fd";
const OMIT: [&str; 3] = [
    "skin/attributes.bin",
    "tissue/attributes.bin",
    "tissue/render.bin",
];

pub(super) fn reference(source: &mut Source, body: &mut Assembly) -> Result<()> {
    body.skin_attributes = Some(
        verified(
            source,
            OMIT[0],
            5_927_196,
            "fdfc88cf6f722bccc81784ecf907da4944b19103e8320f3b5813656ffea3d7ef",
        )?
        .into(),
    );
    body.tissue_attributes = Some(verified(
        source,
        OMIT[1],
        26_697_567,
        "d0c3dd8d427b64bf04f49d191613ddcc96af7899384ecea8e9a6b45d3b3bd934",
    )?);
    Ok(())
}

fn check(bytes: &[u8]) -> Result<()> {
    let digest = format!("{:x}", Sha256::digest(bytes));
    if bytes.len() != SIZE || digest != DIGEST {
        return Err(format!("Incorrect material controls {digest}").into());
    }
    Ok(())
}

pub(super) fn compile(source: &mut Source, out: &Path) -> Result<()> {
    if source.comment() != b"HumanGenProc/1" || source.file_names().any(|name| name == NAME) {
        return Err("Expected the original source archive".into());
    }
    let manifest = String::from_utf8(read(source, "manifest.json", 4 << 20)?)?;
    let mut body = load_reader(&manifest, source.by_name("data.bin")?)?;
    reference(source, &mut body)?;
    let mut controls = editable::skin_controls(&body)?;
    controls.extend(SurfaceFields::grain_signs(&body)?);
    check(&controls)?;
    drop(body);
    let len = editable::SKIN_CONTROL_BYTES / 2;
    let layout = [0, len].map(|offset| Segment {
        offset,
        len,
        kind: Kind::Position,
    });
    let packed = compressed(&controls, &layout)?;
    let mut archive = ZipWriter::new(File::create_new(out)?);
    archive.set_comment(REVISION);
    archive.start_file(
        NAME,
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
    )?;
    archive.write_all(&packed)?;
    for index in 0..source.len() {
        let item = source.by_index(index)?;
        if !OMIT.contains(&item.name()) {
            archive.raw_copy_file(item)?;
        }
    }
    archive.finish()?;
    println!(
        "Material controls {} bytes ({} unpacked)",
        packed.len(),
        controls.len()
    );
    Ok(())
}

pub(super) fn restore(
    source: &mut Source,
    body: &Assembly,
    editable: &mut Vec<u8>,
) -> Result<Vec<u8>> {
    let packed = read(source, NAME, SIZE + OVERHEAD)?;
    let mut controls = decode(&packed, SIZE)?;
    check(&controls)?;
    let signs = controls.split_off(editable::SKIN_CONTROL_BYTES);
    editable::bake_with_controls(body, &controls, editable)?;
    Ok(signs)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reject_missing_and_wrong_material_controls() {
        assert!(super::check(&[]).is_err());
        assert!(super::check(&vec![0; super::SIZE]).is_err());
    }
}
