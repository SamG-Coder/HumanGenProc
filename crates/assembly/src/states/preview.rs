//! Temporary motion and gaze overlays on the checked 12% rest template.
//! All stream validation finishes before any part of the template is swapped.
use super::{Positions, decode, table};
use crate::{Assembly, Hair, quality};
use std::io::Read;

/// Geometry that differs from the rest template. Triangle changes are sparse
/// even in the walking captures. All other topology and materials stay shared.
pub struct Preview {
    key: &'static str,
    changed: &'static [usize],
    full: bool,
    vertices: Vec<Vec<[f32; 3]>>,
    normals: Vec<Vec<[f32; 3]>>,
    triangles: Vec<quality::Diagonals>,
    retessellated: Vec<usize>,
    hair: Vec<Hair>,
}

fn check_rest(base: &Assembly) -> Result<(), String> {
    if base.state_key.is_some()
        || !base.retessellated.is_empty()
        || base.meshes.len() != 2164
        || base.hair.len() != 22
        || base.hair.iter().map(|g| g.anchors.len()).sum::<usize>() != 204_380
    {
        return Err("A preview requires the unposed 12% template with dormant beard banks".into());
    }
    let mut upgraded = 0;
    for mesh in &base.meshes {
        if !mesh.normals.is_empty() {
            if mesh.vertices.len() != mesh.normals.len() {
                return Err("Mismatched render normals".into());
            }
            upgraded += 1;
        } else if mesh.vertices.len() != mesh.original_vertices
            || mesh.triangles.len() != mesh.original_triangles
        {
            return Err("Missing base topology".into());
        }
    }
    if upgraded
        != if base.quality_applied {
            quality::SURFACES
        } else {
            0
        }
    {
        return Err("Incomplete preview template".into());
    }
    Ok(())
}

/// Validate a motion or gaze sample at the same detail level as the template.
pub fn preview(
    base: &Assembly,
    key: &str,
    positions: &[u8],
    render_pose: &[u8],
) -> Result<Preview, String> {
    preview_reader(base, key, positions, render_pose)
}

/// Use a reader for the render supplement to avoid a second 158 MiB buffer
/// in WASM. Viewport detail must supply an empty supplement.
pub fn preview_reader(
    base: &Assembly,
    key: &str,
    positions: &[u8],
    mut render_pose: impl Read,
) -> Result<Preview, String> {
    check_rest(base)?;
    let (&key, entry) = table()
        .get_key_value(key)
        .filter(|(k, _)| quality::pose_bytes(k).is_some())
        .ok_or("Unknown animation sample")?;
    let Positions {
        meshes: mut vertices,
        groom,
    } = decode(base, entry, positions)?;
    let changed = entry.meshes.as_slice();
    let mut normals = vec![Vec::new(); changed.len()];
    let triangles = if base.quality_applied {
        quality::preview(base, key, changed, render_pose, &mut vertices, &mut normals)?
    } else {
        if render_pose.read(&mut [0]).map_err(|e| e.to_string())? != 0 {
            return Err("Viewport sample contains a render supplement".into());
        }
        Vec::new()
    };
    let hair = base
        .hair
        .iter()
        .zip(groom)
        .map(|(g, positions)| Hair {
            positions,
            name: g.name.clone(),
            points: g.points,
            radii: g.radii.clone(),
            anchors: g.anchors.clone(),
            weights: g.weights.clone(),
        })
        .collect();
    Ok(Preview {
        key,
        full: base.quality_applied,
        changed,
        vertices,
        normals,
        retessellated: triangles.iter().map(|patch| patch.id).collect(),
        triangles,
        hair,
    })
}

impl Preview {
    /// The callback may activate, trim or take the guide banks. Mesh and
    /// material data must be treated as read-only. Rest geometry, including
    /// sparse diagonals, is restored when the callback returns an error.
    pub fn with_body<T>(
        mut self,
        base: &mut Assembly,
        f: impl FnOnce(&mut Assembly) -> Result<T, String>,
    ) -> Result<T, String> {
        check_rest(base)?;
        if self.full != base.quality_applied
            || self.changed.iter().enumerate().any(|(i, &id)| {
                let m = &base.meshes[id];
                m.vertices.len() != self.vertices[i].len()
                    || m.normals.len() != self.normals[i].len()
            })
            || self
                .triangles
                .iter()
                .any(|patch| !patch.fits(&base.meshes[patch.id]))
        {
            return Err("Preview detail differs from the target topology".into());
        }
        self.swap(base);
        base.state_key = Some(self.key);
        let guard = Active {
            base,
            preview: self,
        };
        f(guard.base)
    }

    fn swap(&mut self, base: &mut Assembly) {
        for (i, &id) in self.changed.iter().enumerate() {
            let mesh = &mut base.meshes[id];
            std::mem::swap(&mut mesh.vertices, &mut self.vertices[i]);
            std::mem::swap(&mut mesh.normals, &mut self.normals[i]);
        }
        for patch in &mut self.triangles {
            patch.swap(&mut base.meshes[patch.id]);
        }
        std::mem::swap(&mut base.retessellated, &mut self.retessellated);
        std::mem::swap(&mut base.hair, &mut self.hair);
    }
}

struct Active<'a> {
    preview: Preview,
    base: &'a mut Assembly,
}

impl Drop for Active<'_> {
    fn drop(&mut self) {
        self.preview.swap(self.base);
        self.base.state_key = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::states::{self, Presets};
    use std::fs::{File, read, read_to_string};
    use std::time::Instant;

    fn assert_same(actual: &Assembly, expected: &Assembly) {
        assert_eq!(actual.state_key(), expected.state_key());
        assert_eq!(actual.quality_applied, expected.quality_applied);
        assert_eq!(actual.meshes.len(), expected.meshes.len());
        assert_eq!(actual.hair.len(), expected.hair.len());
        for (i, (a, b)) in actual.meshes.iter().zip(&expected.meshes).enumerate() {
            assert_eq!(actual.retessellated(i), expected.retessellated(i));
            assert_eq!(a.name, b.name);
            assert!(a.vertices == b.vertices, "mesh {i} positions");
            assert!(a.normals == b.normals, "mesh {i} normals");
            assert!(a.triangles == b.triangles, "mesh {i} triangles");
            assert!(a.polygon_indices == b.polygon_indices, "mesh {i} polygons");
            assert!(
                a.material_slots == b.material_slots && a.materials == b.materials,
                "mesh {i} slots"
            );
        }
        for (a, b) in actual.hair.iter().zip(&expected.hair) {
            assert_eq!(a.name, b.name);
            assert_eq!(a.points, b.points);
            assert!(
                a.positions == b.positions
                    && a.radii == b.radii
                    && a.anchors == b.anchors
                    && a.weights == b.weights,
                "bank {}",
                a.name
            );
        }
    }

    #[test]
    #[ignore = "requires local assembly, all poses, render supplement and beard pack"]
    fn preview_matches_cold_load_and_restores_template() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let m = read_to_string(dir.join("assembly/manifest.json")).unwrap();
        let render = read_to_string(dir.join("quality_mesh/render.json")).unwrap();
        let fresh =
            || crate::load_reader(&m, File::open(dir.join("assembly/data.bin")).unwrap()).unwrap();
        let supplement = || File::open(dir.join("quality_mesh/render.bin")).unwrap();
        let beard = read(dir.join("beard/guides.bin")).unwrap();

        for full in [false, true] {
            let mut base = fresh();
            let presets = Presets::capture(&base).unwrap();
            states::apply(&mut base, "fat/14", &read(dir.join("fat/14.bin")).unwrap()).unwrap();
            if full {
                quality::apply_reader(&mut base, &render, supplement(), Some("fat/14")).unwrap();
            }
            presets.restore_base(&mut base).unwrap();
            let mut original = fresh();
            if full {
                quality::apply_reader(&mut original, &render, supplement(), None).unwrap();
            }
            assert_same(&base, &original);
            assert!(preview(&base, "fat/14", &[], &[]).is_err());
            for key in states::keys()
                .into_iter()
                .filter(|k| quality::pose_bytes(k).is_some())
            {
                let positions = read(dir.join(format!("{key}.bin"))).unwrap();
                let mut detail = if full {
                    read(dir.join(format!("render_states/{key}.bin"))).unwrap()
                } else {
                    Vec::new()
                };
                let mut cold = fresh();
                states::apply(&mut cold, key, &positions).unwrap();
                if full {
                    assert_eq!(
                        quality::apply_posed_reader(
                            &mut cold,
                            &render,
                            supplement(),
                            key,
                            detail.as_slice()
                        )
                        .unwrap(),
                        quality::SURFACES
                    );
                }
                let start = Instant::now();
                let decoded = preview(&base, key, &positions, &detail).unwrap();
                println!(
                    "full {full}, {key}, {} meshes, {} diagonal patches in {:?}",
                    decoded.vertices.len(),
                    decoded.triangles.len(),
                    start.elapsed()
                );
                let handoff: Result<(), String> = decoded.with_body(&mut base, |active| {
                    assert_same(active, &cold);
                    if key == "eyes/left" {
                        crate::beard::activate(active, &beard)?;
                        let _ = std::mem::take(&mut active.hair);
                        return Err("simulated upload failure".into());
                    }
                    Ok(())
                });
                if key == "eyes/left" {
                    assert_eq!(handoff.unwrap_err(), "simulated upload failure");
                    if full {
                        detail[0] ^= 1;
                    } else {
                        detail.push(0);
                    }
                    assert!(preview(&base, key, &positions, &detail).is_err());
                } else {
                    handoff.unwrap();
                }
                assert_same(&base, &original);
            }
        }
    }
}
