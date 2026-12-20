//! Dump the Studio importer output for an offline Blender comparison.
use human_assembly::{load_reader, quality, states};
use std::fs::{self, File};
use std::io::{BufWriter, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut body = load_reader(
        &fs::read_to_string(".local/assembly/manifest.json")?,
        File::open(".local/assembly/data.bin")?,
    )?;
    states::apply(&mut body, "fat/17", &fs::read(".local/fat/17.bin")?)?;
    quality::apply_reader(
        &mut body,
        &fs::read_to_string(".local/quality_mesh/render.json")?,
        File::open(".local/quality_mesh/render.bin")?,
        Some("fat/17"),
    )?;
    fs::create_dir_all(".local/profile")?;
    for (label, name) in [
        ("skull", "Cranium"),
        ("jaw", "Mandible"),
        ("skin", "Skin   |   Outer surface"),
    ] {
        let mesh = body.meshes.iter().find(|m| m.name == name).ok_or(name)?;
        let mut out = BufWriter::new(File::create(format!(".local/profile/{label}.bin"))?);
        for v in mesh.vertices.iter().flatten() {
            out.write_all(&v.to_le_bytes())?;
        }
        for i in mesh.triangles.iter().flatten() {
            out.write_all(&i.to_le_bytes())?;
        }
        out.flush()?;
    }
    Ok(())
}
