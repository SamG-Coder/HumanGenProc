//! One-time calibration. Full Blender normal tables
//! are never copied into a distribution. The fitter visits one mesh at a time.
use super::super::{grain, limbus::predict as limbus};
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
    /// Align the brain and external soft layers against the retained rest skull.
    /// Bake neural geometry once and share one scalp field across all body states.
    pub fn fit_head(&mut self, body: &mut Assembly) -> Result<(), String> {
        if self.frames.is_empty() || self.scalp.is_some() || body.state_key().is_some() {
            return Err("Head registration requires the original calibrated rest assembly".into());
        }
        let find = |name: &str| {
            body.meshes
                .iter()
                .find(|m| m.name == name)
                .ok_or_else(|| format!("Missing {name}"))
        };
        let scalp = Scalp::new(
            find("Cranium")?,
            find("Epicranial aponeurosis.l")?,
            find("Epicranial aponeurosis.r")?,
        )?;
        human_procedural::cranial::fit(body)?;
        self.scalp = Some(scalp);
        Ok(())
    }

    /// The page writer and subdivision codec must use the same evaluated
    /// positions to locate refined control corners. Keep the original cage
    /// for subdivision prediction and the per-point shader grain attributes.
    pub fn registered_surface(&self, mesh: &Mesh) -> Result<Option<Vec<[f32; 3]>>, String> {
        let Some(scalp) = &self.scalp else {
            return Ok(None);
        };
        if !matches!(
            mesh.layer.split_once(' '),
            Some(("T03" | "T04" | "T06" | "T10", _))
        ) || !mesh.vertices.iter().any(|&p| scalp.map(p) != p)
        {
            return Ok(None);
        }
        let mut vertices = mesh.vertices.clone();
        scalp.map_surface(&mut vertices, &mesh.triangles)?;
        Ok(Some(vertices))
    }

    /// Fit texture orientations directly from the verified base tissue samples.
    pub fn procedural(body: &Assembly) -> Result<Self, String> {
        let (frames, _) = grain::calibrate(body)?;
        Self::with_frames(body, frames)
    }

    /// Compile one byte per rest mesh in assembly order. The low three bits
    /// reverse the corresponding principal axes. World and fan frames use zero.
    pub fn grain_signs(body: &Assembly) -> Result<Vec<u8>, String> {
        let (_, signs) = grain::calibrate(body)?;
        Ok(signs)
    }

    /// Rebuild the frames from the rest controls and authenticated orientation
    /// bytes alone. The caller verifies the calibration archive before use.
    pub fn from_grain_signs(body: &Assembly, signs: &[u8]) -> Result<Self, String> {
        Self::with_frames(body, grain::restore(body, signs)?)
    }

    fn with_frames(body: &Assembly, frames: Vec<[[f32; 4]; 4]>) -> Result<Self, String> {
        Ok(Self {
            fixed: vec![Vec::new(); body.meshes.len()],
            editable: vec![Corrections::default(); 21],
            limbus: limbus(body)?,
            frames,
            scalp: None,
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
            scalp: None,
            cages: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    #[ignore = "requires the original private assembly and tissue samples"]
    fn grain_signs_reproduce_all_frames_without_tissue_samples() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let mut body = human_assembly::load_reader(
            &fs::read_to_string(root.join("assembly/manifest.json")).unwrap(),
            File::open(root.join("assembly/data.bin")).unwrap(),
        )
        .unwrap();
        body.tissue_attributes = Some(fs::read(root.join("tissue/attributes.bin")).unwrap());
        let expected = SurfaceFields::procedural(&body).unwrap();
        let mut signs = SurfaceFields::grain_signs(&body).unwrap();
        assert_eq!(signs.len(), 2164);
        assert!(signs.iter().all(|&v| v < 8));
        body.tissue_attributes.as_mut().unwrap().push(0);
        assert!(SurfaceFields::grain_signs(&body).is_err());
        body.tissue_attributes.as_mut().unwrap().truncate(16);
        assert!(SurfaceFields::grain_signs(&body).is_err());
        body.tissue_attributes = None;
        assert!(SurfaceFields::grain_signs(&body).is_err());
        let restored = SurfaceFields::from_grain_signs(&body, &signs).unwrap();
        assert_eq!(restored.limbus, expected.limbus);
        assert_eq!(restored.cages, expected.cages);
        assert_eq!(restored.editable, expected.editable);
        assert_eq!(restored.fixed, expected.fixed);
        assert_eq!(restored.frames, expected.frames);
        // The serialized table in both original revision 3 manifests.
        let bytes = serde_json::to_vec(&restored.frames).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(bytes)),
            "1770014840350680fb4b244593f72d4043c8398ea5ad0de14a343d30daedb9c9"
        );
        assert!(SurfaceFields::from_grain_signs(&body, &signs[1..]).is_err());
        signs.push(0);
        assert!(SurfaceFields::from_grain_signs(&body, &signs).is_err());
        signs.pop();
        for (kind, invalid) in [(0., 1), (1., 8), (2., 1)] {
            let id = restored
                .frames
                .iter()
                .position(|f| f[3][0] == kind)
                .unwrap();
            let old = std::mem::replace(&mut signs[id], invalid);
            assert!(SurfaceFields::from_grain_signs(&body, &signs).is_err());
            signs[id] = old;
        }
        body.meshes[0].original_vertices += 1;
        assert!(SurfaceFields::from_grain_signs(&body, &signs).is_err());
    }
}
