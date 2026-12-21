//! Predict each guide in the moving skin triangle's frame. Only the difference
//! from the evaluated Blender sample needs to travel with a body composition.
//! The composition digest is verified after reversing this transform.

use crate::{Assembly, Hair, SKIN, triplet};

type Point = [f32; 3];
type Basis = [Point; 3];

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross([x, y, z]: Point, [u, v, w]: Point) -> Point {
    [y * w - z * v, z * u - x * w, x * v - y * u]
}

fn unit(v: Point) -> Result<Point, String> {
    let length2 = dot(v, v);
    if !length2.is_finite() || length2 < 1e-35 {
        return Err("Degenerate guide attachment".into());
    }
    let scale = 1. / length2.sqrt();
    Ok(v.map(|c| c * scale))
}

fn blend([a, b, c]: Basis, [x, y, z]: Point) -> Point {
    std::array::from_fn(|i| a[i] * x + b[i] * y + c[i] * z)
}

// Match the basis in "Groom | Live skin attachment" (tools/groom/groom.rs).
// Both frames are orthonormal. Rotating preserves length even as skin stretches.
fn frame([a, b, c]: Basis) -> Result<Basis, String> {
    let u = unit(sub(b, a))?;
    let n = unit(cross(u, sub(c, a)))?;
    Ok([u, cross(n, u), n])
}

// The source groom evaluates in Blender XYZ millimetres. Working in these
// units vastly reduces rounding residuals near the roots. Keep IEEE f32
// operations in the same order on both the native baker and the WASM host.
fn blender([x, y, z]: Point) -> Point {
    [x * 1000., -z * 1000., y * 1000.]
}

fn canonical([x, y, z]: Point) -> Point {
    [x / 1000., z / 1000., -y / 1000.]
}

/// Rewrite the composition scratch buffer in place. Encoding subtracts
/// predicted coordinate bits modulo 2^32 to preserve even signed zeros.
/// A failed transform leaves unusable scratch and never mutates the body.
pub(super) fn transform(
    body: &Assembly,
    skin: &[u8],
    guides: &mut [u8],
    encode: bool,
) -> Result<(), String> {
    let rest = &body
        .meshes
        .iter()
        .find(|m| m.name == SKIN)
        .ok_or("Missing guide attachment surface")?
        .vertices;
    if body.state_key().is_some() {
        return Err("Expected a rest assembly for guide replay".into());
    }
    replay(rest, skin, &body.hair, guides, encode)
}

fn replay(
    rest: &[Point],
    skin: &[u8],
    regions: &[Hair],
    guides: &mut [u8],
    encode: bool,
) -> Result<(), String> {
    let (moved, tail) = skin.as_chunks::<12>();
    if !tail.is_empty() || moved.len() != rest.len() {
        return Err("Expected rest skin and a matching composition surface".into());
    }
    let (data, tail) = guides.as_chunks_mut::<12>();
    if !tail.is_empty() {
        return Err("Incomplete guide coordinate".into());
    }
    let mut words = data;
    for region in regions {
        if !(2..=32).contains(&region.points)
            || region.anchors.len() != region.weights.len()
            || region.anchors.len().checked_mul(region.points) != Some(region.positions.len())
        {
            return Err("Invalid composition guide layout".into());
        }
        let strands = region.positions.chunks_exact(region.points);
        // Bound each bank once, then pair strands with equally sized rows.
        let rows = words
            .split_off_mut(..region.positions.len())
            .ok_or("Truncated composition guides")?
            .chunks_exact_mut(region.points);
        for (((&ids, &weights), strand), rows) in region
            .anchors
            .iter()
            .zip(&region.weights)
            .zip(strands)
            .zip(rows)
        {
            let ids = ids.map(|i| i as usize);
            if ids.iter().any(|&i| i >= rest.len()) {
                return Err("Guide attachment outside skin".into());
            }
            let start = frame(ids.map(|i| blender(rest[i])))?;
            let triangle = ids.map(|i| blender(triplet(moved[i]).map(f32::from_bits)));
            let end = frame(triangle)?;
            let root = blend(triangle, weights);
            let origin = blender(strand[0]);
            for (&point, word) in strand.iter().zip(rows) {
                let delta = sub(blender(point), origin);
                let local = start.map(|axis| dot(axis, delta));
                let target = blend(end, local);
                let predicted = canonical(std::array::from_fn(|i| root[i] + target[i]));
                for (field, value) in word.as_chunks_mut::<4>().0.iter_mut().zip(predicted) {
                    let bits = u32::from_le_bytes(*field);
                    let result = if encode {
                        bits.wrapping_sub(value.to_bits())
                    } else {
                        bits.wrapping_add(value.to_bits())
                    };
                    *field = result.to_le_bytes();
                }
            }
        }
    }
    if !words.is_empty() {
        return Err("Trailing composition guides".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const REST: Basis = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]];
    // A quarter-turn, translation and a doubled first edge.
    const MOVED: Basis = [[0.75, 1., 0.5], [0.75, 3., 0.5], [-0.25, 1., 0.5]];

    fn bytes(points: &[Point]) -> Vec<u8> {
        points
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect()
    }

    fn guide() -> Hair {
        Hair {
            name: "fixture".into(),
            points: 2,
            positions: vec![[0.25, 0.25, 0.], [0.375, 0.5, 0.125]],
            radii: vec![0.0001; 2],
            anchors: vec![[0, 1, 2]],
            weights: vec![[0.5, 0.25, 0.25]],
        }
    }

    #[test]
    fn rotated_stretched_anchor_moves_root_and_preserves_strand_length() {
        let mut result = vec![0; 24];
        replay(&REST, &bytes(&MOVED), &[guide()], &mut result, false).unwrap();
        assert_eq!(result, bytes(&[[0.5, 1.5, 0.5], [0.25, 1.625, 0.625]]));
    }

    #[test]
    fn residuals_recover_coordinate_bits_at_unaligned_offsets() {
        let mut data = vec![42];
        data.extend(bytes(&[[0.5, 1.5, 0.5], [0.25, 1.625, -0.0]]));
        data[1] += 1;
        let original = data.clone();
        replay(&REST, &bytes(&MOVED), &[guide()], &mut data[1..], true).unwrap();
        assert_eq!(data[1..5], 1u32.to_le_bytes());
        replay(&REST, &bytes(&MOVED), &[guide()], &mut data[1..], false).unwrap();
        assert_eq!(data, original);
    }

    #[test]
    fn rejects_invalid_frames_anchors_and_buffer_lengths() {
        let mut data = [0; 24];
        let moved = bytes(&MOVED);
        let mut invalid = guide();
        invalid.anchors[0][2] = 3;
        assert!(replay(&REST, &moved, &[invalid], &mut data, false).is_err());
        assert!(replay(&REST, &[0; 36], &[guide()], &mut data, false).is_err());
        assert!(replay(&REST, &moved[1..], &[guide()], &mut data, false).is_err());
        assert!(replay(&REST, &moved, &[guide()], &mut data[..12], false).is_err());
        assert!(replay(&REST, &moved, &[], &mut data, false).is_err());
    }
}
