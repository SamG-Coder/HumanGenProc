//! One-time calibration. Full Blender normal tables
//! are never copied into a distribution. The fitter visits one mesh at a time.
use super::super::limbus::predict as limbus;
use super::*;
use human_assembly::states;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

const FIXED: &str = "ecb90d9fe70fa7815a0d6f3df3845380e12f1a92a7667554360d732f7b789575";
const DYNAMIC: &str = "964b37932517276ed2eefb30154f5da036d8981d51ee742d120e0dd54a7acb6d";
const LIMBUS: &str = "fc6f3fac317d61159caa1d96d9f6c71e8ff266b1a53a6a20245bee6d01958b39";
const RECIPE: &str = "7b748e9dc293352682acf71399601c2c3e61bb5ed20fe83ddfc8048e42312a78";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    fixed: Vec<Vec<u32>>,
    editable: Vec<Corrections>,
    opacity: Vec<u32>,
}

fn verify(data: &[u8], expected: &str) -> Result<(), String> {
    if format!("{:x}", Sha256::digest(data)) != expected {
        return Err("Unknown surface calibration data".into());
    }
    Ok(())
}

struct Samples {
    file: BufReader<File>,
    hash: Sha256,
}

impl Samples {
    fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self {
            file: BufReader::new(file),
            hash: Sha256::new(),
        })
    }

    fn finish(mut self, expected: &str) -> Result<(), String> {
        if self.file.read(&mut [0]).map_err(|e| e.to_string())? != 0
            || format!("{:x}", self.hash.finalize()) != expected
        {
            return Err("Wrong reference normal stream".into());
        }
        Ok(())
    }

    fn fit(&mut self, mesh: &Mesh) -> Result<Vec<u32>, String> {
        let mut bytes = vec![0; 12 * mesh.vertices.len()];
        self.file
            .read_exact(&mut bytes)
            .map_err(|e| e.to_string())?;
        self.hash.update(&bytes);
        let normals = polygon_normals::smooth(mesh).map_err(|e| format!("{}: {e}", mesh.name))?;
        let predicted = normals
            .iter()
            .flat_map(|v| v.to_array())
            .map(super::super::pack_component);
        let target = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&v| super::super::pack_component(f32::from_le_bytes(v)));
        corrections(predicted, target)
    }
}

fn corrections(
    predicted: impl Iterator<Item = u8>,
    actual: impl Iterator<Item = u8>,
) -> Result<Vec<u32>, String> {
    let mut codes = vec![];
    for (i, (a, b)) in predicted.zip(actual).enumerate() {
        if i >= 1 << 24 {
            return Err("Oversized calibration field".into());
        }
        if a != b {
            codes.push(((i as u32) << 8) | u32::from(b));
        }
    }
    Ok(codes)
}

impl SurfaceFields {
    /// Runtime materials use a small per-mesh coordinate transform. Neither
    /// measured normal fields nor surface colour tables enter this program.
    pub fn procedural(body: &Assembly) -> Result<Self, String> {
        Ok(Self {
            fixed: vec![Vec::new(); body.meshes.len()],
            editable: vec![Corrections::default(); 21],
            limbus: limbus(body)?,
            frames: super::super::grain::frames(body)?,
            cages: body
                .meshes
                .iter()
                .map(|m| match m.layer.split_once(' ') {
                    Some(("T04" | "T05" | "T08", _)) => m.vertices.clone(),
                    _ => Vec::new(),
                })
                .collect(),
        })
    }

    /// Optionally retain only fixed components more than one SNORM8
    /// step from the Blender measurement. This protects ill-conditioned
    /// slivers while leaving the live meshes and eye opacity procedural.
    pub fn calibrate_normals(&mut self, body: &Assembly, source: &Self) -> Result<(), String> {
        if self.frames.is_empty()
            || self.fixed.iter().any(|set| !set.is_empty())
            || !source.frames.is_empty()
            || source.fixed.len() != body.meshes.len()
        {
            return Err("Expected procedural surfaces and measured calibration".into());
        }
        let mut total = 0;
        for ((out, codes), mesh) in self.fixed.iter_mut().zip(&source.fixed).zip(&body.meshes) {
            if codes.is_empty() {
                continue;
            }
            let normals = polygon_normals::smooth(mesh)?;
            check_codes(codes, normals.len() * 3)?;
            for &code in codes {
                let i = (code >> 8) as usize;
                let predicted = super::super::pack_component(normals[i / 3][i % 3]) as i8;
                if predicted.abs_diff(code as i8) > 1 {
                    out.push(code);
                    total += 1;
                }
            }
        }
        println!("Calibrated {total} fixed shading components above one SNORM8 step");
        Ok(())
    }

    /// Compile from authenticated measurements. State data must pass the same
    /// geometry, order and attachment checks as the runtime editor.
    pub fn compile(
        body: &Assembly,
        dir: &Path,
        mut read_state: impl FnMut(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Vec<u8>, String> {
        let mut stream = Samples::open(&dir.join("normals.bin"))?;
        let mut fixed = Vec::with_capacity(body.meshes.len());
        for (id, mesh) in body.meshes.iter().enumerate() {
            fixed.push(if MESHES.contains(&id) {
                vec![]
            } else {
                stream.fit(mesh)?
            });
        }
        stream.finish(FIXED)?;

        let mut stream = Samples::open(&dir.join("dynamic.bin"))?;
        let mut presets = states::Presets::capture(body)?;
        let mut editable = Vec::with_capacity(21);
        for percentage in 12..=32 {
            let mut set = Corrections::default();
            let state = if percentage == 12 {
                body
            } else {
                let key = format!("fat/{percentage}");
                presets.stage(&key, &read_state(&key)?, &[])?.0
            };
            for (id, codes) in MESHES.into_iter().zip(&mut set) {
                *codes = stream.fit(&state.meshes[id])?;
            }
            println!(
                "{percentage}% composition components: {:?}",
                set.each_ref().map(Vec::len)
            );
            editable.push(set);
        }
        stream.finish(DYNAMIC)?;
        validate(&editable)?;

        let mut observed = vec![0; 25_088];
        let mut input = Samples::open(&dir.join("limbus.bin"))?;
        input
            .file
            .read_exact(&mut observed)
            .map_err(|e| e.to_string())?;
        input.hash.update(&observed);
        input.finish(LIMBUS)?;
        let opacity = corrections(limbus(body)?.into_iter(), observed.into_iter())?;
        println!(
            "Fixed: {} component corrections. Editable: {}. Limbus: {}.",
            fixed.iter().map(Vec::len).sum::<usize>(),
            editable.iter().flatten().map(Vec::len).sum::<usize>(),
            opacity.len()
        );
        serde_json::to_vec(&Recipe {
            fixed,
            editable,
            opacity,
        })
        .map_err(|e| e.to_string())
    }

    pub fn load(body: &Assembly, bytes: &[u8]) -> Result<Self, String> {
        verify(bytes, RECIPE)?;
        let Recipe {
            fixed,
            editable,
            opacity,
        } = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if fixed.len() != body.meshes.len() {
            return Err("Inconsistent normal inventory".into());
        }
        for (codes, mesh) in fixed.iter().zip(&body.meshes) {
            check_codes(codes, mesh.vertices.len() * 3)?;
        }
        validate(&editable)?;
        let mut limbus = limbus(body)?;
        check_codes(&opacity, limbus.len())?;
        for code in opacity {
            limbus[(code >> 8) as usize] = code as u8;
        }
        verify(&limbus, LIMBUS)?;
        Ok(Self {
            fixed,
            editable,
            limbus,
            frames: Vec::new(),
            cages: Vec::new(),
        })
    }
}
