//! Export only changed points for the editable Blender source, in mm.
//! Use the same two registration passes as the calibrated studio bake.
use human_procedural::{cranial, scalp::Scalp};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let local = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let src = local.join("assembly");
    let mut body = human_assembly::load_reader(
        &fs::read_to_string(src.join("manifest.json"))?,
        File::open(src.join("data.bin"))?,
    )?;
    let find = |name: &str| {
        body.meshes
            .iter()
            .find(|m| m.name == name)
            .ok_or("Missing head anchor")
    };
    let scalp = Scalp::new(
        find("Cranium")?,
        find("Epicranial aponeurosis.l")?,
        find("Epicranial aponeurosis.r")?,
    )?;
    let original: Vec<_> = body.meshes.iter().map(|m| m.vertices.clone()).collect();
    cranial::fit(&mut body)?;
    let dir = local.join("head-transfer");
    fs::create_dir_all(&dir)?;
    let mut stream = BufWriter::new(File::create(dir.join("points.bin"))?);
    for (id, (mesh, old)) in body.meshes.iter_mut().zip(original).enumerate() {
        match mesh.layer.split_whitespace().next() {
            Some("T03" | "T04" | "T06" | "T10")
                if mesh.vertices.iter().any(|&p| scalp.map(p) != p) =>
            {
                scalp.map_surface(&mut mesh.vertices, &mesh.triangles)?
            }
            Some("T09" | "T02") if id != 57 => {
                for p in &mut mesh.vertices {
                    *p = scalp.map(*p);
                }
            }
            _ => {}
        }
        for (i, (&p, o)) in mesh.vertices.iter().zip(old).enumerate() {
            if p == o {
                continue;
            }
            stream.write_all(&(id as u32).to_le_bytes())?;
            stream.write_all(&(i as u32).to_le_bytes())?;
            for v in [(p[0] - o[0]), (o[2] - p[2]), (p[1] - o[1])] {
                stream.write_all(&(1000. * v).to_le_bytes())?;
            }
        }
    }
    stream.flush()?;
    let mut field = File::create(dir.join("scalp.bin"))?;
    for x in scalp.coefficients() {
        field.write_all(&x.to_le_bytes())?;
    }
    Ok(())
}
