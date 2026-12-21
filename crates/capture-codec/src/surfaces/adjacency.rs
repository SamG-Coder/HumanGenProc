//! Rebuild triangles from an oppositely wound edge of a recent face.
//! The reference selects one of 28 previous faces, one of its three
//! edges and one of three rotations back into the original corner order.
//! Only the remaining corner needs an index. A zero tag starts a new
//! patch with three explicit indices. All coding is local to one draw.

use crate::plane;
const WINDOW: usize = 28;
type Face = [u8; 6];

fn corners(face: Face) -> [u16; 3] {
    let [a, b, c, d, e, f] = face;
    [
        u16::from_le_bytes([a, b]),
        u16::from_le_bytes([c, d]),
        u16::from_le_bytes([e, f]),
    ]
}

#[cfg(not(target_arch = "wasm32"))]
fn reference(prior: &[Face], current: [u16; 3]) -> (u8, usize) {
    for (back, &previous) in prior.iter().rev().take(WINDOW).enumerate() {
        let p = corners(previous);
        for edge in 0..3 {
            let a = p[(edge + 1) % 3];
            let b = p[edge];
            for start in 0..3 {
                if current[start] == a && current[(start + 1) % 3] == b {
                    return ((1 + 9 * back + 3 * edge + start) as u8, (start + 2) % 3);
                }
            }
        }
    }
    (0, 0)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn encode(indices: &[u8]) -> (Vec<u8>, usize) {
    use crate::encoder::write_plane;
    let faces = indices.as_chunks::<6>().0;
    let mut tags = Vec::with_capacity(faces.len());
    let mut lo = Vec::with_capacity(faces.len());
    let mut hi = Vec::with_capacity(faces.len());
    let mut next = 0u16;
    for (i, &face) in faces.iter().enumerate() {
        let ids = corners(face);
        let (tag, free) = reference(&faces[..i], ids);
        tags.push(tag);
        for (j, id) in ids.into_iter().enumerate() {
            if tag == 0 || j == free {
                let [l, h] = next.wrapping_sub(id).to_le_bytes();
                lo.push(l);
                hi.push(h);
                next = next.max(id.saturating_add(1));
            }
        }
    }
    let mut output = Vec::new();
    write_plane(&tags, &mut output);
    write_plane(&lo, &mut output);
    write_plane(&hi, &mut output);
    let shared = tags.iter().filter(|&&tag| tag != 0).count();
    (output, shared)
}

pub(super) fn decode(
    src: &mut &[u8],
    scratch: &mut [u8],
    indices: &mut [u8],
) -> Result<(), String> {
    let faces = indices.as_chunks_mut::<6>().0;
    let mut tags = vec![0; faces.len()];
    plane(src, &mut tags)?;
    let n = faces.len() + 2 * tags.iter().filter(|&&v| v == 0).count();
    let (lo, hi) = scratch[..2 * n].split_at_mut(n);
    plane(src, lo)?;
    plane(src, hi)?;
    let mut cursor = 0;
    let mut next = 0u16;
    let mut corner = || {
        let id = next.wrapping_sub(u16::from_le_bytes([lo[cursor], hi[cursor]]));
        cursor += 1;
        next = next.max(id.saturating_add(1));
        id
    };
    for (i, tag) in tags.into_iter().enumerate() {
        let ids = if tag == 0 {
            [corner(), corner(), corner()]
        } else {
            let code = usize::from(tag) - 1;
            let back = 1 + code / 9;
            if back > i || back > WINDOW {
                return Err("Invalid adjacent triangle".into());
            }
            let edge = code / 3 % 3;
            let p = corners(faces[i - back]);
            let mut ids = [p[(edge + 1) % 3], p[edge], corner()];
            ids.rotate_right(code % 3);
            ids
        };
        faces[i].copy_from_slice(ids.map(u16::to_le_bytes).as_flattened());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoder::write_plane;

    #[test]
    fn every_edge_and_rotation_preserves_original_corner_order() {
        let first = [0u16, 65535, 2];
        for lag in [1, 2, WINDOW, WINDOW + 1] {
            for edge in 0..3 {
                for start in 0..3 {
                    let mut last = [first[(edge + 1) % 3], first[edge], 1];
                    last.rotate_right(start);
                    let mut faces = vec![[5u16, 6, 7]; lag + 1];
                    faces[0] = first;
                    faces[lag] = last;
                    let raw: Vec<_> = faces
                        .into_iter()
                        .flatten()
                        .flat_map(u16::to_le_bytes)
                        .collect();
                    let (bytes, shared) = encode(&raw);
                    assert_eq!(shared, usize::from(lag <= WINDOW));
                    let mut restored = vec![0; raw.len()];
                    let mut src = &bytes[..];
                    decode(&mut src, &mut vec![0; raw.len()], &mut restored).unwrap();
                    assert!(src.is_empty());
                    assert_eq!(restored, raw);
                }
            }
        }
    }

    #[test]
    fn rejects_references_before_start_and_reserved_tags() {
        for tag in [1, 252, 253, 254, 255] {
            let mut bytes = vec![];
            for lane in [tag, 0, 0] {
                write_plane(&[lane], &mut bytes);
            }
            assert!(decode(&mut &bytes[..], &mut [0; 6], &mut [0; 6]).is_err());
        }
        let (bytes, _) = encode(&[0; 6]);
        for i in 0..bytes.len() {
            assert!(decode(&mut &bytes[..i], &mut [0; 6], &mut [0; 6]).is_err());
        }
    }
}
