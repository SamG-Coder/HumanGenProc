//! Re-evaluate the four normalized 3D noise fields, F1 pore distances
//! and adipose colour ramp from the scene's Rest grain coordinates.
//! Only the settings of this material revision are supported.
use std::num::Wrapping;

use super::{SIZE, SKIN_BYTES, TISSUE_BYTES, generate};
use crate::states::surface_replay::SHELL;

const COUNT: usize = SKIN_BYTES / 44;
pub(super) const START: usize = SIZE - SKIN_BYTES - TISSUE_BYTES;
pub(super) const TRIPLES: usize = COUNT * 12;

type Point = [f32; 3];

// Bob Jenkins' public-domain lookup3 finalizer. The lattice uses exactly
// three signed coordinates (12 bytes) and seed 13. All operations wrap.
#[inline]
fn lattice(cell: [i32; 3]) -> u32 {
    let mut words = cell.map(|v| (v as u32).wrapping_add(0xdead_beef + 12 + 13));
    for (step, rotation) in [14, 11, 25, 16, 4, 14, 24].into_iter().enumerate() {
        let i = (step + 2) % 3;
        let previous = words[(i + 2) % 3];
        words[i] = (words[i] ^ previous).wrapping_sub(previous.rotate_left(rotation));
    }
    words[2]
}

#[inline]
fn gradient(cell: [i32; 3], delta: Point) -> f32 {
    let h = lattice(cell) & 15;
    let u = delta[usize::from(h >= 8)];
    let v = delta[match h {
        0..4 => 1,
        12 | 14 => 0,
        _ => 2,
    }];
    let sign = |x: f32, bit: u32| f32::from_bits(x.to_bits() ^ ((h >> bit) << 31));
    sign(u, 0) + sign(v, 1)
}

#[inline]
fn noise(p: Point) -> f32 {
    let base = p.map(|v| v.floor() as i32);
    let t: Point = std::array::from_fn(|i| p[i] - base[i] as f32);
    let fade = t.map(|x| x * x * x * (x * (6. * x - 15.) + 10.));
    let mut values: [f32; 8] = std::array::from_fn(|k| {
        let side: [i32; 3] = std::array::from_fn(|i| ((k >> i) & 1) as i32);
        gradient(
            std::array::from_fn(|i| base[i] + side[i]),
            std::array::from_fn(|i| t[i] - side[i] as f32),
        )
    });
    for (axis, w) in fade.into_iter().enumerate() {
        for i in 0..(4 >> axis) {
            values[i] = (1. - w) * values[2 * i] + w * values[2 * i + 1];
        }
    }
    0.982 * values[0]
}

pub(super) fn fbm(p: Point, scale: f32, octaves: usize, roughness: f32) -> f32 {
    let mut point = p.map(|x| x * scale);
    let (mut total, mut weights, mut weight) = (0., 0., 1.);
    for _ in 0..octaves {
        total += noise(point) * weight;
        weights += weight;
        point = point.map(|v| v * 2.);
        weight *= roughness;
    }
    0.5 * total / weights + 0.5
}

// PCG3D with signed integer shifts, as required by the scene's F1 cells.
#[inline]
fn jitter(cell: [i32; 3]) -> Point {
    let mut q = cell.map(|x| Wrapping(x) * Wrapping(1_664_525) + Wrapping(1_013_904_223));
    for pass in 0..2 {
        for axis in 0..3 {
            q[axis] += q[(axis + 1) % 3] * q[(axis + 2) % 3];
        }
        if pass == 0 {
            q = q.map(|v| v ^ (v >> 16));
        }
    }
    q.map(|v| (v.0 & i32::MAX) as f32 / 2_147_483_648.)
}

fn pore(p: Point) -> f32 {
    let p = p.map(|v| v * 2.6);
    let base = p.map(|v| v.floor() as i32);
    let t: Point = std::array::from_fn(|i| p[i] - base[i] as f32);
    let mut best = f32::INFINITY;
    for z in -1..=1 {
        for y in -1..=1 {
            for x in -1..=1 {
                let offset = [x, y, z];
                let centre = jitter(std::array::from_fn(|i| base[i] + offset[i]));
                let d: Point = std::array::from_fn(|i| (offset[i] as f32 + centre[i]) - t[i]);
                best = best.min(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
            }
        }
    }
    best.sqrt()
}

pub(super) fn fields(p: Point) -> [f32; 5] {
    [
        fbm(p, 0.059, 4, 0.59),
        fbm(p, 2.3, 3, 0.58),
        fbm(p, 0.68, 4, 0.58),
        pore(p),
        fbm(p, 3.8, 3, 0.5),
    ]
}

fn fat(p: Point) -> [u8; 3] {
    let dark = [0.533_276_4, 0.230_740_06, 0.034_339_808];
    let light = [1., 0.723_055_1, 0.230_740_06];
    // Blender measures from the upper stop. Reversing this expression
    // can move an 8-bit sample across a rounding boundary.
    let f = ((fbm(p, 0.22, 4, 0.59) - 0.74) / (0.26 - 0.74)).clamp(0., 1.);
    std::array::from_fn(|i| (255. * ((1. - f) * light[i] + f * dark[i])).round_ties_even() as u8)
}

fn coordinate(row: &[u8; 44]) -> Result<Point, String> {
    let p: Point = std::array::from_fn(|i| f32::from_le_bytes(row.as_chunks::<4>().0[3 + i]));
    if p.iter().all(|x| x.is_finite() && x.abs() <= 5000.) {
        Ok(p)
    } else {
        Err("Invalid material coordinate".into())
    }
}

pub(super) fn adipose(
    rows: &[[u8; 44]],
    tissue: &mut [u8],
    ids: &[usize],
    encode: bool,
) -> Result<(), String> {
    // Both surfaces use T02 material slot 3 at identical rest coordinates.
    // The other slots and the eye and skin tissue samples are zero.
    let (prefix, slots) = tissue.split_at_mut(3 * 2 * SHELL * 3);
    let (colours, suffix) = slots.split_at_mut(2 * SHELL * 3);
    if prefix.iter().chain(suffix.iter()).any(|&v| v != 0) {
        return Err("Unexpected editable tissue sample".into());
    }
    let (outer, inner) = colours.split_at_mut(SHELL * 3);
    for ((a, b), id) in outer
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .zip(inner.as_chunks_mut::<3>().0)
        .zip(ids.iter().copied())
    {
        let expected = fat(coordinate(&rows[id])?);
        if encode {
            if *a != expected || *b != expected {
                return Err(format!("Adipose shader mismatch at skin point {id}"));
            }
            *a = [0; 3];
            *b = [0; 3];
        } else {
            *a = expected;
            *b = expected;
        }
    }
    Ok(())
}

// Use the vacant tissue span for scratch. Keeping the original expanded
// size avoids a second large allocation in WASM. Empty planes compress to
// one constant byte each and preserve the pinned field offsets.
pub(super) fn transform(bytes: &mut [u8], encode: bool) -> Result<(), String> {
    let ids = generate::retained(bytes)?;
    apply(&mut bytes[START..], &ids, encode)
}

pub(super) fn apply(data: &mut [u8], ids: &[usize], encode: bool) -> Result<(), String> {
    if data.len() != SKIN_BYTES + TISSUE_BYTES || ids.len() != SHELL {
        return Err("Incorrect material fields".into());
    }
    let (skin, tissue) = data.split_at_mut(SKIN_BYTES);
    if encode {
        adipose(skin.as_chunks::<44>().0, tissue, ids, true)?;
    } else {
        if skin[2 * TRIPLES..]
            .iter()
            .chain(tissue.iter())
            .any(|&v| v != 0)
        {
            return Err("Unexpected data in generated texture fields".into());
        }
        tissue[..2 * TRIPLES].copy_from_slice(&skin[..2 * TRIPLES]);
    }
    skin_fields(skin, &mut tissue[..2 * TRIPLES], encode)?;
    if encode {
        skin[..2 * TRIPLES].copy_from_slice(&tissue[..2 * TRIPLES]);
        skin[2 * TRIPLES..].fill(0);
    }
    tissue[..2 * TRIPLES].fill(0);
    if !encode {
        adipose(skin.as_chunks::<44>().0, tissue, ids, false)?;
    }
    Ok(())
}

/// The compact exterior reads the two control spans directly from its
/// recipe. No adipose correspondence, scratch or samples are needed.
pub(super) fn skin_fields(
    skin: &mut [u8],
    controls: &mut [u8],
    encode: bool,
) -> Result<(), String> {
    if skin.len() != SKIN_BYTES || controls.len() != 2 * TRIPLES {
        return Err("Incorrect skin fields".into());
    }
    let (attributes, grains) = controls.split_at_mut(TRIPLES);
    for (i, ((row, attr), grain)) in skin
        .as_chunks_mut::<44>()
        .0
        .iter_mut()
        .zip(attributes.chunks_exact_mut(12))
        .zip(grains.chunks_exact_mut(12))
        .enumerate()
    {
        if encode {
            attr.copy_from_slice(&row[..12]);
            grain.copy_from_slice(&row[12..24]);
        } else {
            row[..12].copy_from_slice(attr);
            row[12..24].copy_from_slice(grain);
        }
        let sample = fields(coordinate(row)?).map(f32::to_le_bytes);
        if encode {
            if row[24..] != *sample.as_flattened() {
                return Err(format!("Skin shader mismatch at point {i}"));
            }
        } else {
            row[24..].copy_from_slice(sample.as_flattened());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalized_origin_and_rounding_boundary() {
        let [a, b, c, d, e] = fields([0.; 3]);
        assert_eq!([a, b, c, e], [0.5; 4]);
        assert!((d - 0.352_118).abs() < 0.000_001);
        assert_eq!(fat([0.; 3]), [195, 122, 34]);
        assert_eq!(fat([28.875, 7.625, -5.]), [159, 83, 19]);
    }
    #[test]
    fn invalid_coordinates_never_reach_the_lattice() {
        for bad in [f32::NAN, f32::INFINITY, -5001.] {
            let mut sample = [0u8; 44];
            sample[20..24].copy_from_slice(&bad.to_le_bytes());
            assert!(coordinate(&sample).is_err());
        }
    }
}
