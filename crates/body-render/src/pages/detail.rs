//! Local T09 refinements. Keep every original draw vertex in place, even
//! when it is no longer referenced. The walk permutation and follicles refer
//! to those exact indices. Only the skin index list and its tail change.
mod adipose;
mod weights;
pub(super) use weights::Weights;

use super::{Batch, Mesh, Vec3, pack_component};
use std::sync::Arc;

const BASE: u32 = 134_709;
const FACES: u32 = 268_845;
const MAX: usize = 8 << 20;
const MASK: u32 = (1 << 18) - 1;
const WEIGHT: u32 = (1 << 14) - 1;

struct Point {
    offset: Vec3,
    class: u8,
    clearance: f32,
}

pub struct SkinDetail {
    pub(super) jaw: Vec<u8>,
    removed: Vec<u32>,
    points: Vec<Point>,
    anchors: Arc<[u32]>,
    triangles: Vec<u32>,
    lip_binding: bool,
}

/// Measured lip boundary on the current composition, in engine metres.
/// Its height changes with adipose displacement, even at the centreline.
/// Assigning the other bank to one vertex stretches the closed cheek
/// across the open mouth. Build this once per surface, outside draw loops.
#[derive(Default)]
pub(crate) struct LipSeam {
    samples: Vec<[f32; 2]>,
}

impl LipSeam {
    pub(crate) fn height(&self, x: f32) -> Option<f32> {
        if !x.is_finite() || x.abs() > 0.030 {
            return None;
        }
        let at = self.samples.partition_point(|p| p[0] < x);
        // The two terminal vertices are shared by both lips. Extend the
        // nearest sample through the short taper to each corner.
        if at == 0 {
            return self.samples.first().map(|p| p[1]);
        }
        let [x0, y0] = self.samples[at - 1];
        let Some(&[x1, y1]) = self.samples.get(at) else {
            return Some(y0);
        };
        Some(y0 + (y1 - y0) * ((x - x0) / (x1 - x0)))
    }

    pub(crate) fn side(&self, [x, y, z]: [f32; 3]) -> u8 {
        if !(1.533..=1.542).contains(&y) || z < 0.090 {
            return 0;
        }
        match self.height(x) {
            Some(h) if y >= h => 1,
            Some(_) => 2,
            None => 0,
        }
    }
}

impl SkinDetail {
    pub(crate) fn lip_seam(&self, skin: &[[f32; 3]]) -> Result<LipSeam, String> {
        let mut seam = LipSeam::default();
        if !self.lip_binding {
            return Ok(seam);
        }
        for (point, binding) in self.points.iter().zip(self.anchors.chunks_exact(3)) {
            if point.class != 1 {
                continue;
            }
            let mut pos = Vec3::ZERO;
            for &word in binding {
                let p = skin
                    .get((word & MASK) as usize)
                    .ok_or("Missing lip anchor")?;
                pos += Vec3::from(*p) * ((word >> 18) as f32 / WEIGHT as f32);
            }
            pos += point.offset;
            if !pos.is_finite() || !in_region(pos, 1) {
                return Err("Invalid lip seam position".into());
            }
            seam.samples.push([pos.x, pos.y]);
        }
        seam.samples.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
        Ok(seam)
    }

    /// The host checks the package digest before handing over compressed data.
    pub fn compressed(bytes: &[u8]) -> Result<Self, String> {
        let raw =
            miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(bytes, MAX + BASE as usize)
                .map_err(|_| "Invalid compressed skin detail")?;
        let (mesh, weights) = raw.split_at(
            raw.len()
                .checked_sub(BASE as usize)
                .ok_or("Missing mandible bindings")?,
        );
        Self::parse(mesh, weights)
    }

    fn parse(raw: &[u8], weights: &[u8]) -> Result<Self, String> {
        if weights.len() != BASE as usize
            || raw.len() < 16
            || raw.len() > MAX
            || &raw[..4] != b"HGD1"
        {
            return Err("Invalid skin detail header".into());
        }
        let mut words = raw[4..]
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        let [n, m, t] = std::array::from_fn(|_| u64::from(words.next().unwrap()));
        if n == 0
            || n > u64::from(FACES - 12)
            || m == 0
            || m > u64::from(MASK) + 1
            || t == 0
            || 16 + 4 * n + 28 * m + 12 * t != raw.len() as u64
        {
            return Err("Invalid skin detail counts".into());
        }
        let removed: Vec<_> = words.by_ref().take(n as usize).collect();
        if removed[0] < 12
            || removed.last().unwrap() >= &FACES
            || removed.windows(2).any(|p| p[0] >= p[1])
        {
            return Err("Invalid skin detail removal".into());
        }
        let mut points = Vec::with_capacity(m as usize);
        let mut anchors = Vec::with_capacity(3 * m as usize);
        for _ in 0..m {
            let offset = Vec3::from_array(std::array::from_fn(|_| {
                f32::from_bits(words.next().unwrap())
            }));
            let packed = words.next().unwrap();
            let class = packed & 0xffff;
            let ids: [u32; 3] = std::array::from_fn(|_| words.next().unwrap());
            if !offset.is_finite()
                || offset.length_squared() > 0.10 * 0.10
                || !matches!(class, 0..=4 | 7 | 8)
                || ids.iter().any(|word| !(8..BASE).contains(&(word & MASK)))
                || ids.iter().map(|word| word >> 18).sum::<u32>() != WEIGHT
            {
                return Err("Invalid skin attachment".into());
            }
            points.push(Point {
                offset,
                class: class as u8,
                clearance: (packed >> 16) as f32 * 0.000001,
            });
            anchors.extend(ids);
        }
        let triangles: Vec<_> = words.collect();
        if triangles
            .iter()
            .any(|&id| !(8..BASE + m as u32).contains(&id))
            || triangles
                .chunks_exact(3)
                .any(|t| t[0] == t[1] || t[0] == t[2] || t[1] == t[2])
        {
            return Err("Invalid replacement triangle".into());
        }
        let lip_binding = (1..=4).all(|id| points.iter().any(|p| p.class == id));
        Ok(Self {
            lip_binding,
            jaw: weights.to_vec(),
            removed,
            points,
            anchors: anchors.into(),
            triangles,
        })
    }

    pub(crate) fn bindings(&self) -> &Arc<[u32]> {
        &self.anchors
    }

    pub fn has_mouth(&self) -> bool {
        self.lip_binding
    }

    pub fn change(&self) -> (usize, isize) {
        (
            self.points.len(),
            (self.triangles.len() / 3) as isize - self.removed.len() as isize,
        )
    }

    pub(super) fn apply(
        &self,
        mesh: &Mesh,
        batch: &mut Batch,
        jaw: &Weights,
    ) -> Result<(), String> {
        if mesh.vertices.len() != BASE as usize
            || mesh.triangles.len() != FACES as usize
            || batch.indices.len() != 3 * FACES as usize
        {
            return Err("Surface detail requires the original skin topology".into());
        }
        // Mesh IDs are independent of material splitting and draw order.
        let mut ids = vec![u32::MAX; BASE as usize];
        for (&source, &draw) in mesh.triangles.iter().flatten().zip(&batch.indices) {
            ids[source as usize] = draw;
        }
        // The constant T09 ambient factor leaves one byte for the original
        // Mandible membership in rest, authored and recorded poses.
        for (i, &index) in ids.iter().enumerate().skip(8) {
            let v = batch
                .vertices
                .get_mut(index as usize)
                .ok_or("Incomplete skin mapping")?;
            let mut params = v[5].to_ne_bytes();
            params[1..3].copy_from_slice(&jaw.skin(i).to_be_bytes());
            v[5] = u32::from_ne_bytes(params);
        }
        let mut remove = self.removed.iter().copied().peekable();
        let mut dst = 0;
        for face in 0..FACES {
            if remove.next_if_eq(&face).is_some() {
                continue;
            }
            let src = 3 * face as usize;
            if dst != src {
                batch.indices.copy_within(src..src + 3, dst);
            }
            dst += 3;
        }
        batch.indices.truncate(dst);
        let start = batch.vertices.len();
        batch.vertices.reserve(self.points.len());
        for (i, (point, binding)) in self
            .points
            .iter()
            .zip(self.anchors.chunks_exact(3))
            .enumerate()
        {
            let mut pos = Vec3::ZERO;
            let mut rgb = Vec3::ZERO;
            let mut interpolated = Vec3::ZERO;
            let mut best = 0;
            let mut v = [0; 6];
            for &word in binding {
                let id = ids[(word & MASK) as usize];
                let source = *batch
                    .vertices
                    .get(id as usize)
                    .ok_or("Unbound skin vertex")?;
                let weight = word >> 18;
                let w = weight as f32 / WEIGHT as f32;
                pos += position(&source) * w;
                let [r, g, b, _] = source[4].to_ne_bytes();
                let [nx, ny, nz, _] = source[3].to_ne_bytes();
                interpolated += Vec3::new(nx as i8 as f32, ny as i8 as f32, nz as i8 as f32) * w;
                rgb += Vec3::new(r as f32, g as f32, b as f32) * w;
                if weight > best {
                    v = source;
                    best = weight;
                }
            }
            pos += point.offset;
            if v[4].to_ne_bytes()[3] != 1 || !in_region(pos, point.class) {
                return Err(format!(
                    "Detail outside registered surface at point {i}: {pos:?}"
                ));
            }
            v[..3].copy_from_slice(&pos.to_array().map(f32::to_bits));
            let [r, g, b] = rgb.round().to_array().map(|x| x as u8);
            v[4] = u32::from_ne_bytes([r, g, b, 1]);
            // negative snorm normal.w denotes a refinement. Reserve six
            // bits for the class and upper two bits of the attachment ID.
            let mut normal = v[3].to_ne_bytes();
            if point.class <= 2 && pos.y > 1.46 {
                normal[..3].copy_from_slice(
                    &interpolated
                        .normalize_or_zero()
                        .to_array()
                        .map(pack_component),
                );
            }
            let arm = if normal[3] == 127 { 64 } else { 0 };
            normal[3] = 0u8.wrapping_sub(1 + 4 * point.class + arm + (i >> 16) as u8);
            v[3] = u32::from_ne_bytes(normal);
            let mut params = v[5].to_ne_bytes();
            if pos.y > 1.46 {
                // Mouth roughness is constant outside the orbital field.
                // Reclaim it for 16-bit hinge weights on short split edges.
                params[..2].copy_from_slice(&jaw.point(i).to_le_bytes());
            }
            params[2..].copy_from_slice(&(i as u16).to_le_bytes());
            v[5] = u32::from_ne_bytes(params);
            batch.vertices.push(v);
        }
        let mut normals = vec![Vec3::ZERO; self.points.len()];
        for triangle in self.triangles.chunks_exact(3) {
            let mut face = [0; 3];
            for (slot, &id) in face.iter_mut().zip(triangle) {
                *slot = if id < BASE {
                    ids[id as usize] as usize
                } else {
                    start + (id - BASE) as usize
                };
                if *slot >= batch.vertices.len() {
                    return Err("Missing detail boundary".into());
                }
            }
            let [a, b, c] = face.map(|id| position(&batch.vertices[id]));
            let n = (b - a).cross(c - a);
            for id in face {
                if id >= start {
                    normals[id - start] += n;
                }
                batch.indices.push(id as u32);
            }
        }
        for ((v, n), p) in batch.vertices[start..]
            .iter_mut()
            .zip(normals)
            .zip(&self.points)
        {
            if p.class <= 2 && position(v).y > 1.46 {
                continue;
            }
            if let Some(n) = n.try_normalize() {
                let mut packed = v[3].to_ne_bytes();
                packed[..3].copy_from_slice(&n.to_array().map(pack_component));
                v[3] = u32::from_ne_bytes(packed);
            }
        }
        Ok(())
    }
}

fn position(v: &[u32; 6]) -> Vec3 {
    Vec3::new(
        f32::from_bits(v[0]),
        f32::from_bits(v[1]),
        f32::from_bits(v[2]),
    )
}

fn in_region(p: Vec3, class: u8) -> bool {
    let distal = (p.y < 0.22 && p.y > -0.10 && p.x.abs() < 0.32 && p.z.abs() < 0.38)
        || ((0.50..1.05).contains(&p.y) && (0.14..0.45).contains(&p.x.abs()) && p.z.abs() < 0.28);
    let mouth = (1.46..1.59).contains(&p.y) && p.x.abs() < 0.09 && (0.025..0.18).contains(&p.z);
    match class {
        7 | 8 => distal,
        1..=4 => mouth,
        _ => distal || mouth,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut bytes = b"HGD1".to_vec();
        // Replace source face 12 using a single new point on edge 8,9.
        for word in [
            1u32,
            1,
            2,
            12,
            0,
            0,
            0,
            7,
            8 | (8192 << 18),
            9 | (8191 << 18),
            10,
            8,
            BASE,
            10,
            BASE,
            9,
            10,
        ] {
            bytes.extend(word.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn compressed_skin_has_separate_geometry_and_mandible_membership() {
        let mut raw = sample();
        raw.extend(vec![37; BASE as usize]);
        let zipped = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
        let detail = SkinDetail::compressed(&zipped).unwrap();
        assert_eq!(detail.change(), (1, 1));
        assert_eq!(detail.jaw[0], 37);
        assert!(!detail.has_mouth());
        assert!(SkinDetail::compressed(&zipped[..zipped.len() / 2]).is_err());
        assert!(
            SkinDetail::compressed(&miniz_oxide::deflate::compress_to_vec_zlib(b"HGD1", 6))
                .is_err()
        );
    }

    #[test]
    fn invalid_attachments_never_enter_the_gpu_bank() {
        let weights = vec![0; BASE as usize];
        let raw = sample();
        assert!(SkinDetail::parse(&raw, &weights[1..]).is_err());
        for (word, value) in [
            (0, 0),
            (1, u32::MAX),
            (4, 11),
            (5, f32::NAN.to_bits()),
            (6, 0.11f32.to_bits()),
            (8, 5),
            (9, 8),
            (11, BASE),
            (12, 10),
            (13, BASE + 1),
        ] {
            let mut broken = raw.clone();
            broken[4 * word..4 * word + 4].copy_from_slice(&value.to_le_bytes());
            assert!(SkinDetail::parse(&broken, &weights).is_err(), "word {word}");
        }
    }

    #[test]
    fn nail_and_lip_classes_cannot_move_to_a_different_body_region() {
        let lip = Vec3::new(0., 1.538, 0.121);
        let foot = Vec3::new(0.08, 0.02, 0.17);
        let hand = Vec3::new(-0.26, 0.73, 0.02);
        for class in [1, 2, 3, 4, 7, 8] {
            assert_eq!(in_region(lip, class), class < 5);
            assert_eq!(in_region(hand, class), class >= 7);
            assert_eq!(in_region(foot, class), class >= 7);
            assert!(!in_region(Vec3::Y, class));
        }
    }
}
