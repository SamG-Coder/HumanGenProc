//! The T02 offsets came from a sealed T09 surface. On opening, a purely
//! posterior offset crosses the oral lining. Turn each offset into its own
//! lip bank while keeping the measured rim depth and the existing topology.

use super::super::{MASK, WEIGHT};
use super::{Batch, MISSING, Mesh, SkinDetail, Vec3, area, pack_component, position, skin_id};

// T02's outer surface follows T09 at 1.4 mm. Allow a micrometre for
// float conversion and interpolation of a point on a split edge.
const OUTER_LIMIT: f32 = 0.001401;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn inset(x: f32, dy: f32, class: u8, offset: Vec3, inner_mean: f32) -> Vec3 {
    let upper = match class {
        1 => true,
        2 => false,
        _ => dy >= 0.,
    };
    // This is a geometric clearance estimate. The banks return to a
    // single posterior direction before the shared commissure. Blend
    // through the 13 mm ridge search band back to the captured offsets.
    let sign = if upper { 1. } else { -1. };
    let y = sign * 0.8 * (1. - smooth(0.025, 0.0274, x));
    let mut depth = offset.length();
    if depth > OUTER_LIMIT {
        // Two steep inner-shell gradients next to the seam can roll a
        // face through 90 degrees on opening. Ease those gradients towards
        // the measured local mean, retaining exact depth at the cut.
        let ease = smooth(0., 0.0007, dy.abs()) * (1. - smooth(0.002, 0.005, dy.abs()));
        depth += 0.5 * ease * (inner_mean - depth);
    }
    let target = Vec3::new(0., y, -(1. - y * y).sqrt()) * depth;
    let gain = (1. - smooth(0.0274, 0.030, x)) * (1. - smooth(0., 0.013, dy.abs()));
    offset.lerp(target, gain)
}

fn anchor(detail: &SkinDetail, skin: &Mesh, vertex: &[u32; 6]) -> Result<(Vec3, u8), String> {
    let tag = vertex[3].to_ne_bytes()[3] as i8;
    if tag >= 0 {
        let id = skin_id(vertex) as usize;
        let p = skin.vertices.get(id).ok_or("Missing T02 lip anchor")?;
        return Ok((Vec3::from(*p), 0));
    }
    // A split point can be almost coincident with a measured T09 vertex.
    // Use the same barycentric attachment and explicit bank as the skin.
    let [_, _, lo, mid] = vertex[5].to_ne_bytes();
    let id = u32::from_le_bytes([lo, mid, (tag.unsigned_abs() - 1) & 3, 0]) as usize;
    let point = detail.points.get(id).ok_or("Missing split lip point")?;
    let mut pos = Vec3::ZERO;
    for &word in &detail.anchors[3 * id..3 * id + 3] {
        let p = skin.vertices[(word & MASK) as usize];
        pos += Vec3::from(p) * ((word >> 18) as f32 / WEIGHT as f32);
    }
    Ok((pos + point.offset, point.class))
}

pub(super) fn fit(detail: &SkinDetail, skin: &Mesh, batch: &mut Batch) -> Result<(), String> {
    let seam = detail.lip_seam(&skin.vertices)?;
    let mut samples = Vec::new();
    let mut inner_sum = 0.;
    let mut count = 0;
    for (i, vertex) in batch.vertices.iter().enumerate() {
        // Loose bound in shell space before the exact T09 lookup.
        let p = position(vertex);
        if p.x.abs() >= 0.04 || !(1.51..1.565).contains(&p.y) || p.z < 0.075 {
            continue;
        }
        let (origin, class) = anchor(detail, skin, vertex)?;
        let Some(height) = seam.height(origin.x) else {
            continue;
        };
        let dy = origin.y - height;
        if origin.z < 0.090 || dy.abs() >= 0.013 {
            continue;
        }
        let offset = p - origin;
        let depth = offset.length();
        if depth > OUTER_LIMIT && dy.abs() < 0.004 && origin.x.abs() < 0.027 {
            inner_sum += depth;
            count += 1;
        }
        samples.push((i, origin, class, dy));
    }
    if count == 0 {
        return Err("Missing inner T02 lip surface".into());
    }
    let mean = inner_sum / count as f32;
    let mut slots = vec![MISSING; batch.vertices.len()];
    let mut moved = Vec::with_capacity(samples.len());
    for (i, origin, class, dy) in samples {
        let vertex = &mut batch.vertices[i];
        let offset = inset(origin.x.abs(), dy, class, position(vertex) - origin, mean);
        vertex[..3].copy_from_slice(&(origin + offset).to_array().map(f32::to_bits));
        // The caller computes normals for all newly inserted vertices.
        if (vertex[3].to_ne_bytes()[3] as i8) >= 0 {
            slots[i] = moved.len() as u32;
            moved.push(i);
        }
    }
    // A neighbouring original point can participate in both old and new
    // faces. Include both sets when calculating its area-weighted normal.
    let mut normals = vec![Vec3::ZERO; moved.len()];
    for tri in batch.indices.chunks_exact(3) {
        let ids: [usize; 3] = std::array::from_fn(|k| tri[k] as usize);
        let targets = ids.map(|id| slots[id]);
        if targets == [MISSING; 3] {
            continue;
        }
        let n = area(ids.map(|id| position(&batch.vertices[id])));
        for slot in targets {
            if slot != MISSING {
                normals[slot as usize] += n;
            }
        }
    }
    for (id, n) in moved.into_iter().zip(normals) {
        if let Some(unit) = n.try_normalize() {
            let vertex = &mut batch.vertices[id];
            let mut packed = vertex[3].to_ne_bytes();
            packed[..3].copy_from_slice(&unit.to_array().map(pack_component));
            vertex[3] = u32::from_ne_bytes(packed);
        }
    }
    Ok(())
}

/// Verify both shells including the original faces adjacent to the split.
/// A rim wall has two distinct vertices on the same skin anchor and
/// therefore a zero-area reference, but must still have finite area.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(super) fn check_shells(detail: &SkinDetail, skin: &Mesh, batch: &Batch) {
    let seam = detail.lip_seam(&skin.vertices).unwrap();
    let mut counts = [0; 2];
    for tri in batch.indices.chunks_exact(3) {
        let vertices: [_; 3] = std::array::from_fn(|i| &batch.vertices[tri[i] as usize]);
        let points = vertices.map(position);
        if points
            .iter()
            .any(|p| p.x.abs() > 0.035 || !(1.51..1.565).contains(&p.y) || p.z < 0.085)
        {
            continue;
        }
        let anchors = vertices.map(|v| anchor(detail, skin, v).unwrap().0);
        if !anchors.iter().any(|p| {
            seam.height(p.x)
                .is_some_and(|h| (p.y - h).abs() < 0.013 && p.z >= 0.090)
        }) {
            continue;
        }
        let n = area(points);
        assert!(n.length_squared() > 0., "Collapsed lip shell face {tri:?}");
        let reference = area(anchors);
        if reference == Vec3::ZERO {
            assert!(vertices.iter().all(|v| (v[3].to_ne_bytes()[3] as i8) < 0));
            counts[1] += 1;
            continue;
        }
        assert!(n.dot(reference) > 0., "Reversed lip shell face {tri:?}");
        let direction = n.dot(anchors[0] - points[0]).signum();
        for (origin, point) in anchors.into_iter().zip(points) {
            assert!(
                direction * n.dot(origin - point) > 0.,
                "Inward fold at {tri:?}"
            );
        }
        counts[0] += 1;
    }
    assert!(counts[0] > 0 && counts[1] > 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_banks_retain_their_depth_and_meet_at_the_corner() {
        for depth in [0.0014, 0.0021] {
            let start = Vec3::new(0., 0., -depth);
            let upper = inset(0., 0., 1, start, 0.0023);
            let lower = inset(0., 0., 2, start, 0.0023);
            assert!(upper.y > 0. && lower.y < 0.);
            for offset in [upper, lower] {
                assert!(offset.z < 0.);
                assert!((offset.length() - depth).abs() < 1e-8);
            }
            let at = |x, y, side| inset(x, y, side, start, 0.0023);
            assert_eq!(at(0.0275, 0., 1), at(0.0275, 0., 2));
            assert_eq!(at(0., 0.013, 0), start);
            assert_eq!(at(0.030, 0.001, 0), start);
        }
    }
}
