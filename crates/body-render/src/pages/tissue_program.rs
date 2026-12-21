//! Per-slot shader instructions for fixed tissues. The 16-bit payload
//! indexes one texture frame, or stores a generated insertion weight.
//! The high byte occupies classes 17..32 until the upload pass runs.
use human_assembly::Mesh;

fn profile(material: &str) -> Result<u8, String> {
    match material {
        "Muscle" => Ok(1),
        "Cord" => Ok(2),
        "Muscle.001" | "Muscle.002" | "Muscle.003" | "Muscle.004" | "Cord.001" | "Cord.002"
        | "Cord.003" | "Cord.004" => Ok(3),
        "Artery" => Ok(4),
        "Vein" => Ok(5),
        "Lymph" => Ok(6),
        "Nerve" => Ok(7),
        "Bile" => Ok(8),
        "Fat" => Ok(9),
        "Organ" => Ok(10),
        "Bowel" => Ok(11),
        "Brain" => Ok(12),
        "Cartilage" => Ok(13),
        "Heart" => Ok(14),
        "Liver" => Ok(15),
        "Lung" => Ok(16),
        _ => Err(format!("No shader for {material}")),
    }
}

// Custom point attributes on these meshes use linear interpolation across
// the control triangle. The final positions use a different smoothing rule.
// Carry the small difference in the word which will later hold roughness.
// The page codec can regenerate it on every complete patch.
fn offset(rest: [f32; 3], point: [f32; 3]) -> u32 {
    let mut word = 0;
    for i in 0..3 {
        let delta = ((rest[i] - point[i]) * 256_000.).round().clamp(-512., 511.);
        word |= (delta as i32 as u32 & 1023) << (10 * i);
    }
    word
}

fn grain_offsets(mesh: &Mesh, cage: &[[f32; 3]]) -> Result<Vec<u32>, String> {
    let n = cage.len();
    if n != mesh.original_vertices
        || mesh.triangles.len() != 6 * mesh.original_triangles
        || n > mesh.vertices.len()
    {
        return Err("Invalid material control mesh".into());
    }
    let mut offsets = vec![0; mesh.vertices.len()];
    for (i, &p) in cage.iter().enumerate() {
        offsets[i] = offset(p, mesh.vertices[i]);
    }
    for group in mesh.triangles.chunks_exact(6) {
        let corners = [group[0][0], group[2][0], group[4][0]];
        if corners.iter().any(|&id| id as usize >= n) {
            return Err("Missing material control point".into());
        }
        let points = corners.map(|id| cage[id as usize]);
        let centre = group[1][1] as usize;
        let mut put = |index: usize, point: [f32; 3]| -> Result<(), String> {
            if !(n..mesh.vertices.len()).contains(&index) {
                return Err("Invalid material subdivision".into());
            }
            offsets[index] = offset(point, mesh.vertices[index]);
            Ok(())
        };
        put(
            centre,
            std::array::from_fn(|j| points.iter().map(|p| p[j] * (1. / 3.)).sum()),
        )?;
        for i in 0..3 {
            let edge = group[2 * i][1] as usize;
            if group[2 * i + 1][1] as usize != centre || group[(2 * i + 3) % 6][2] as usize != edge
            {
                return Err("Unexpected material patch".into());
            }
            put(
                edge,
                std::array::from_fn(|j| (points[i][j] + points[(i + 1) % 3][j]) * 0.5),
            )?;
        }
    }
    Ok(offsets)
}

pub(super) struct Program {
    frame: u16,
    slots: Vec<Option<u8>>,
    insertion: Vec<u16>,
    offsets: Vec<u32>,
}

impl Program {
    pub fn new(mesh: &Mesh, frame: u16, cage: Option<&[[f32; 3]]>) -> Result<Self, String> {
        let slots = mesh
            .materials
            .iter()
            .map(|slot| {
                slot.as_deref()
                    .and_then(|n| n.strip_prefix("Tissue   |   "))
                    .map(profile)
                    .transpose()
            })
            .collect::<Result<Vec<_>, _>>()?;
        let insertion = if slots.contains(&Some(3)) {
            super::grain::insertion(mesh)?
        } else {
            Vec::new()
        };
        Ok(Self {
            frame,
            slots,
            insertion,
            offsets: cage
                .map(|c| grain_offsets(mesh, c))
                .transpose()?
                .unwrap_or_default(),
        })
    }

    pub fn code(&self, slot: usize, i: usize, rough: u8) -> Option<([u8; 4], [u8; 4])> {
        let profile = self.slots[slot]?;
        let payload = if profile == 3 {
            self.insertion[i]
        } else {
            self.frame
        };
        let [lo, hi] = payload.to_le_bytes();
        Some((
            [lo, hi, rough, 16 + profile],
            self.offsets.get(i).copied().unwrap_or(0).to_le_bytes(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shader_instruction_preserves_frame_or_insertion_across_material_seams() {
        let p = Program {
            frame: 1200,
            slots: vec![Some(1), None, Some(3)],
            insertion: vec![65535],
            offsets: vec![513],
        };
        assert_eq!(p.code(0, 0, 99), Some(([176, 4, 99, 17], [1, 2, 0, 0])));
        assert_eq!(p.code(1, 0, 99), None);
        assert_eq!(p.code(2, 0, 99), Some(([255, 255, 99, 19], [1, 2, 0, 0])));
        assert!(profile("unknown").is_err());
        assert_eq!(profile("Cord.002").unwrap(), 3);
    }
}
