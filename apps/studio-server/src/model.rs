//! The packer verifies source hashes. Mount the stored streams read-only,
//! preserving the archive's CRC checks and never extracting member paths.

use std::io::{self, Read, Seek};
use zip::{CompressionMethod, ZipArchive};

pub struct Model<R> {
    pub archive: ZipArchive<R>,
    pub manifest_headers: String,
}

pub(super) fn preset_percent(percent: &str) -> bool {
    percent.len() == 2 && percent.parse::<u8>().is_ok_and(|n| (13..=32).contains(&n))
}

fn preset(name: &str) -> Option<&str> {
    let key = name.strip_suffix(".bin")?;
    let percent = key.strip_prefix("fat/")?;
    preset_percent(percent).then_some(key)
}

pub fn editable(name: &str) -> bool {
    matches!(
        name,
        "manifest.json"
            | "data.bin"
            | "beard/guides.bin"
            | "skin/attributes.bin"
            | "tissue/attributes.bin"
            | "tissue/render.bin"
            | "quality_mesh/render.json"
            | "quality_mesh/render.bin"
    ) || preset(name).is_some()
}

// These legacy captures are still part of the verified archive, but are
// neither announced on the manifest nor accessible via the editor's routes.
fn capture(name: &str) -> bool {
    matches!(
        name.strip_prefix("render_states/").unwrap_or(name),
        "motion/1.bin"
            | "motion/18.bin"
            | "motion/35.bin"
            | "eyes/converge.bin"
            | "eyes/down.bin"
            | "eyes/left.bin"
            | "eyes/right.bin"
            | "eyes/up.bin"
    )
}

impl<R: Read + Seek> Model<R> {
    pub fn mount(source: R) -> io::Result<Self> {
        let mut archive = ZipArchive::new(source)?;
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid model.hgp layout");
        let legacy = archive.index_for_name("manifest.json").is_some()
            && archive.index_for_name("data.bin").is_some();
        let presets =
            || (13..=32).all(|p| archive.index_for_name(&format!("fat/{p}.bin")).is_some());
        let valid = match archive.comment() {
            b"HumanGenProc/1" => {
                legacy
                    || (archive.len() == 21
                        && archive.index_for_name("beard/guides.bin").is_some()
                        && presets())
            }
            b"HumanGenProc/Generated1" => archive.len() == 20 && presets(),
            _ => false,
        };
        if !valid {
            return Err(invalid());
        }
        let mut keys = Vec::new();
        let mut extras = Vec::new();
        let mut next_header = 0;
        for i in 0..archive.len() {
            let entry = archive.by_index_raw(i)?;
            let name = entry.name();
            // The packer writes consecutive members in directory order. A gap
            // can hide a duplicate name that a ZIP name index would merge.
            if entry.header_start() != next_header
                || entry.compression() != CompressionMethod::Stored
                || entry.encrypted()
                || !entry.is_file()
                || entry.size() != entry.compressed_size()
                || entry.name_raw() != name.as_bytes()
            {
                return Err(invalid());
            }
            next_header = entry
                .data_start()
                .checked_add(entry.size())
                .ok_or_else(invalid)?;
            if capture(name) {
                continue;
            }
            if !editable(name) {
                return Err(invalid());
            }
            if let Some(key) = preset(name) {
                keys.push(key.to_owned());
            } else if !matches!(name, "manifest.json" | "data.bin") {
                extras.push(name.to_owned());
            }
        }
        if next_header != archive.central_directory_start() {
            return Err(invalid());
        }
        let manifest_headers = format!(
            "X-Assembly-States: {}\r\nX-Assembly-Extras: {}\r\n",
            keys.join(","),
            extras.join(",")
        );
        Ok(Self {
            archive,
            manifest_headers,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn mounts(revision: &str, last: u8, beard: bool) -> bool {
        let mut pack = ZipWriter::new(Cursor::new(Vec::new()));
        pack.set_comment(revision.to_owned());
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for i in 13..=last {
            pack.start_file(format!("fat/{i}.bin"), opts).unwrap();
            pack.write_all(b"HGPRCP02").unwrap();
        }
        if beard {
            pack.start_file("beard/guides.bin", opts).unwrap();
            pack.write_all(b"bank").unwrap();
        }
        Model::mount(pack.finish().unwrap()).is_ok()
    }

    #[test]
    fn generated_archive_requires_exactly_the_twenty_presets() {
        let generated = "HumanGenProc/Generated1";
        assert!(mounts(generated, 32, false));
        assert!(!mounts(generated, 32, true));
        assert!(!mounts(generated, 31, false));
        assert!(!mounts(generated, 31, true));
        assert!(!mounts("HumanGenProc/1", 32, false));
        assert!(mounts("HumanGenProc/1", 32, true));
    }
}
