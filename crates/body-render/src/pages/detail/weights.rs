//! Resolve one hinge influence for each T09 point before separating draw
//! pages. The two T02 shells and the beard must follow the same attachment
//! as the outer skin, even when a shell's own position is behind the lips.
use super::{BASE, Batch, LipSeam, MASK, SkinDetail, Vec3, WEIGHT};
use human_assembly::Assembly;

#[derive(Default)]
pub(in crate::pages) struct Weights {
    base: Vec<u16>,
    refined: Vec<u16>,
    seam: LipSeam,
}

fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let x = ((v - a) / (b - a)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

// The Blender weight field is smooth across the sealed scan. Restrict the
// correction to the measured lip banks. The taper was checked for triangle
// inversion at all 21 mapped compositions and 14 jaw excursions.
fn influence(p: [f32; 3], side: u8, original: f32) -> f32 {
    let [x, y, z] = p.map(|v| v * 1000.);
    if x.abs() >= 27.4 || (y - 1538.).abs() >= 32. {
        return original;
    }
    let u = x / 27.4;
    let aperture = (1. - u * u).powf(1.3) * (1. - smooth(7., 32., (y - 1538.).abs()));
    let (lower, visible) = match side {
        1 | 3 => (false, 1.),
        2 | 4 => (true, 1.),
        _ => (
            y < 1538.3 - 1.3 * smooth(15., 28., x.abs()),
            smooth(75., 104., z),
        ),
    };
    let target = if lower { 0.82 } else { 0. };
    original + (target - original) * aperture * visible
}

impl Weights {
    pub(in crate::pages) fn bind(
        detail: Option<&SkinDetail>,
        body: &Assembly,
    ) -> Result<Self, String> {
        let Some(d) = detail.filter(|d| d.has_mouth()) else {
            return Ok(Self::default());
        };
        let skin = &body
            .meshes
            .get(1652)
            .ok_or("Missing mouth surface")?
            .vertices;
        if skin.len() != BASE as usize {
            return Err("Incorrect skin attachment domain".into());
        }
        let seam = d.lip_seam(skin)?;
        let mut base: Vec<_> = d.jaw.iter().map(|&x| u16::from(x) * 257).collect();
        for (v, &p) in base.iter_mut().zip(skin) {
            if (1.506..1.570).contains(&p[1]) && p[0].abs() < 0.028 {
                *v = (65535. * influence(p, seam.side(p), *v as f32 / 65535.)).round() as u16;
            }
        }
        // The actual cut takes precedence over the interpolated crease.
        for tri in d.triangles.chunks_exact(3) {
            if let Some(side) = tri
                .iter()
                .filter(|&&i| i >= BASE)
                .map(|&i| d.points[(i - BASE) as usize].class)
                .find(|c| matches!(c, 1 | 2))
            {
                for i in tri
                    .iter()
                    .copied()
                    .filter(|&i| i < BASE)
                    .map(|i| i as usize)
                {
                    if skin[i][1] < 1.46 {
                        return Err("Lip edge outside head".into());
                    }
                    base[i] =
                        (65535. * influence(skin[i], side, d.jaw[i] as f32 / 255.)).round() as u16;
                }
            }
        }
        let mut refined = vec![0; d.points.len()];
        for (i, (point, binding)) in d.points.iter().zip(d.anchors.chunks_exact(3)).enumerate() {
            if point.class > 4 || (point.class == 0 && skin[(binding[0] & MASK) as usize][1] < 1.46)
            {
                continue;
            }
            let mut pos = Vec3::ZERO;
            let mut jaw = 0.;
            for &word in binding {
                let id = (word & MASK) as usize;
                let w = (word >> 18) as f32 / WEIGHT as f32;
                pos += Vec3::from(skin[id]) * w;
                jaw += d.jaw[id] as f32 * w;
            }
            refined[i] = (65535.
                * influence((pos + point.offset).to_array(), point.class, jaw / 255.))
            .round() as u16;
        }
        Ok(Self {
            base,
            refined,
            seam,
        })
    }

    pub(in crate::pages) fn enabled(&self) -> bool {
        !self.base.is_empty()
    }

    pub(super) fn skin(&self, id: usize) -> u16 {
        self.base.get(id).copied().unwrap_or(0)
    }

    pub(super) fn point(&self, id: usize) -> u16 {
        self.refined.get(id).copied().unwrap_or(0)
    }

    pub(in crate::pages) fn adipose(&self, batch: &mut Batch) -> Result<(), String> {
        if !self.enabled() {
            return Ok(());
        }
        for vertex in &mut batch.vertices {
            if vertex[4].to_ne_bytes()[3] != 8 {
                continue;
            }
            let tag = vertex[3].to_ne_bytes()[3] as i8;
            let mut params = vertex[5].to_ne_bytes();
            let (bank, high) = if tag < 0 {
                (&self.refined, tag.unsigned_abs() - 1)
            } else {
                (&self.base, tag as u8)
            };
            let id = u32::from_le_bytes([params[2], params[3], high & 3, 0]);
            // Fat has fixed roughness 97 and ambient 255. Restore them
            // in the shader so no vertex stride or draw bandwidth is added.
            let w = bank.get(id as usize).ok_or("Invalid T02 jaw attachment")?;
            params[..2].copy_from_slice(&w.to_le_bytes());
            vertex[5] = u32::from_ne_bytes(params);
        }
        Ok(())
    }

    // One weight per root keeps free ends of long strands on the same side.
    pub(in crate::pages) fn guide(&self, ids: [u32; 3], weights: [f32; 3], root: [f32; 3]) -> u8 {
        let mut w = ids
            .into_iter()
            .zip(weights)
            .map(|(i, k)| self.base[i as usize] as f32 * k / 65535.)
            .sum::<f32>();
        let side = self.seam.side(root);
        if side != 0 {
            w = influence(root, side, w);
        }
        (w.clamp(0., 1.) * 250.).round() as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lips_drive_inner_lining_and_preserve_original_cheek_weights() {
        let seam = [0., 1.5383, 0.121];
        for side in 1..=4 {
            let w = influence(seam, side, 0.3);
            assert!((w - if side % 2 == 0 { 0.82 } else { 0. }).abs() < 1e-6);
            assert_eq!(influence([0.030, 1.538, 0.105], side, 0.3), 0.3);
            assert_eq!(influence([0., 1.47, 0.105], side, 0.3), 0.3);
        }
        assert_eq!(influence([0., 1.531, 0.068], 0, 0.43), 0.43);
    }
}
