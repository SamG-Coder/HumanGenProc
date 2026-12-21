//! Rest guide predictors. The corrected T09 triangle and barycentric weights
//! place each root. Strand offsets, bending and taper retain exact IEEE-word
//! corrections. Keep the active banks in the pinned inventory's original order.
use super::{INVENTORY, MAGIC, SIZE, SKIN_BYTES, TISSUE_BYTES, check_inventory};
use crate::triplet;
use std::collections::HashMap;

type Point = [f32; 3];
type Row = [u8; 12];
type Word = [u8; 4];

// 19 nonempty guide banks in the fixed inventory. Three dormant beard banks
// occupy no bytes. Brow and lash guides have more samples than body guides.
const BANKS: [(usize, usize); 19] = [
    (9887, 7),
    (408, 9),
    (424, 9),
    (16360, 7),
    (930, 7),
    (2742, 7),
    (12496, 7),
    (2538, 7),
    (27426, 7),
    (78, 10),
    (78, 10),
    (29857, 7),
    (11844, 7),
    (27015, 7),
    (1026, 7),
    (35265, 7),
    (25756, 7),
    (125, 10),
    (125, 10),
];

// For t = i / (samples - 1), the shared radius ratio is
// 0.035 + 0.965 * (1 - t^2.25)^0.82. Round the samples once to f32 here
// to avoid platform-dependent powf. Keep all rounding corrections.
const BODY: [f32; 7] = [
    1., 0.98593307, 0.93266827, 0.8302075, 0.66837347, 0.43005088, 0.035,
];
const BROW: [f32; 9] = [
    1., 0.9926421, 0.96488756, 0.9120192, 0.8302075, 0.7151136, 0.5604905, 0.3542539, 0.035,
];
const LASH: [f32; 10] = [
    1., 0.99435616, 0.9730875, 0.93266827, 0.870395, 0.78346825, 0.6683735, 0.5197763, 0.32705063,
    0.035,
];

// Store one face ID per strand. Compact forward at bake time and expand
// backwards on restore, so each three-word result overwrites only spent IDs.
fn anchors(
    rows: &mut [Row],
    faces: &[Row],
    lookup: Option<&HashMap<Row, u32>>,
) -> Result<(), String> {
    let n = rows.len();
    if let Some(lookup) = lookup {
        for i in 0..n {
            let id = lookup
                .get(&rows[i])
                .ok_or("Missing guide anchor triangle")?;
            rows.as_flattened_mut()[4 * i..4 * i + 4].copy_from_slice(&id.to_le_bytes());
        }
        rows.as_flattened_mut()[4 * n..].fill(0);
    } else {
        if rows.as_flattened()[4 * n..].iter().any(|&v| v != 0) {
            return Err("Unexpected guide anchor padding".into());
        }
        for i in (0..n).rev() {
            let id = u32::from_le_bytes(rows.as_flattened().as_chunks::<4>().0[i]);
            rows[i] = *faces
                .get(id as usize)
                .ok_or("Invalid guide anchor triangle")?;
        }
    }
    Ok(())
}

#[inline]
fn correct(word: &mut Word, prediction: f32, encode: bool) -> f32 {
    let src = u32::from_le_bytes(*word);
    let dst = if encode {
        src.wrapping_sub(prediction.to_bits())
    } else {
        src.wrapping_add(prediction.to_bits())
    };
    *word = dst.to_le_bytes();
    f32::from_bits(if encode { src } else { dst })
}

fn root(skin: &[Row], face: Row, weight: &mut Row, encode: bool) -> Result<Point, String> {
    let [a, b, c] = triplet(face).map(|v| v as usize);
    if a.max(b).max(c) >= skin.len() {
        return Err("Invalid guide skin index".into());
    }
    let [x, y, _] = triplet(*weight).map(f32::from_bits);
    let z = correct(
        &mut weight.as_chunks_mut::<4>().0[2],
        (1. - f64::from(x) - f64::from(y)) as f32,
        encode,
    );
    if [x, y, z].iter().any(|v| !(-1e-5..=1.00001).contains(v)) || (x + y + z - 1.).abs() > 1e-5 {
        return Err("Invalid guide weights".into());
    }
    let [u, v, w] = [a, b, c].map(|i| triplet(skin[i]).map(|b| f64::from(f32::from_bits(b))));
    Ok(std::array::from_fn(|k| {
        (u[k] * f64::from(x) + v[k] * f64::from(y) + w[k] * f64::from(z)) as f32
    }))
}

// Seven-point body strands fit this four-component curve relative to the root:
// d(t) = a*t + b*t^2 + c*t*sin(5.4*t) + e*t*cos(5.4*t), t = i/6.
// Samples 1..4 encode the controls. Extrapolate the initial tangent, then
// use fixed least-squares predictors for samples 3 and 4. For 5 and 6 the
// coefficients below reproduce the four basis functions from the preceding
// samples (minimum norm including the root for 6). Precomputing them avoids
// trigonometry and matrix solves at runtime. Brow and lash strands instead
// continue the initial bend with a cubic. Every step uses corrected samples.
#[inline]
fn next<const N: usize>(p: &[Point; N], i: usize, k: usize) -> f32 {
    let base = p[0][k];
    let d = |j: usize| p[j][k] - base;
    base + match i {
        1 => 0.,
        2 => 2. * d(1),
        3 if N == 7 => -2.54 * d(1) + 2.766 * d(2),
        4 if N == 7 => 3. * d(1) - 4.474 * d(2) + 3.314 * d(3),
        5 if N == 7 => -5. * d(1) + 8.10805 * d(2) - 7.4774 * d(3) + 4.054025 * d(4),
        6 if N == 7 => {
            -3.1220462 * d(1) + 2.0627413 * d(2) + 1.8174824 * d(3) - 4.1982894 * d(4)
                + 3.2674546 * d(5)
        }
        3 => 3. * (d(2) - d(1)),
        _ => 4. * (d(i - 1) + d(i - 3)) - 6. * d(i - 2) - d(i - 4),
    }
}

fn strands<const N: usize>(
    skin: &[Row],
    ids: &[Row],
    weights: &mut [Row],
    positions: &mut [Row],
    radii: &mut [Word],
    taper: [f32; N],
    encode: bool,
) -> Result<(), String> {
    let n = ids.len();
    // Separate each sample in the wire stream so the low-entropy root
    // and tip corrections do not mix with the larger bend controls.
    let points = positions.to_vec();
    let widths = radii.to_vec();
    for j in 0..n {
        let start = root(skin, ids[j], &mut weights[j], encode)?;
        let mut p = [[0.; 3]; N];
        let mut radius = 0.;
        for i in 0..N {
            let sample = i * n + j;
            let strand = j * N + i;
            let (src, dst) = if encode {
                (strand, sample)
            } else {
                (sample, strand)
            };
            let mut xyz = points[src];
            let mut width = widths[src];
            for (k, word) in xyz.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let pred = if i == 0 { start[k] } else { next(&p, i, k) };
                p[i][k] = correct(word, pred, encode);
            }
            let predicted = radius * taper[i];
            let r = correct(&mut width, predicted, encode);
            if i == 0 {
                // Match the assembly's one micrometre root tolerance.
                let [x, y, z] = std::array::from_fn(|k| p[0][k] - start[k]);
                if x * x + y * y + z * z > 1e-12 {
                    return Err("Detached guide root".into());
                }
                radius = r;
            } else if r.to_bits().abs_diff(predicted.to_bits()) > 4 {
                // Every non-root sample in this pinned revision is at
                // most four representable f32 values from the taper.
                return Err("Invalid guide taper correction".into());
            }
            if !r.is_finite() || r < 0. || p[i].iter().any(|x| !x.is_finite()) {
                return Err("Invalid guide sample".into());
            }
            positions[dst] = xyz;
            radii[dst] = width;
        }
    }
    Ok(())
}

// The last resident mesh before the guide banks is T09. Derive the two
// offsets from the pinned counts instead of duplicating offsets from JSON.
const VERTICES: usize = SKIN_BYTES / 44;
const TRIANGLES: usize = 268_845;
const POLYGONS: usize = 268_755;
const END: usize = SIZE - SKIN_BYTES - TISSUE_BYTES;
const GUIDE_START: usize = {
    let mut offset = END;
    let mut i = 0;
    while i < BANKS.len() {
        let (n, points) = BANKS[i];
        offset -= n * (16 * points + 24);
        i += 1;
    }
    offset
};
const SKIN_START: usize = GUIDE_START - 12 * VERTICES - 16 * TRIANGLES - 4 * POLYGONS;

/// Requires restored skin geometry. Encode before generate::transform,
/// restore afterwards. Discard the buffer on error and verify the full
/// reconstructed digest before publishing any arrays.
pub(super) fn transform(bytes: &mut [u8], encode: bool) -> Result<(), String> {
    if bytes.len() != SIZE || !bytes.starts_with(MAGIC) {
        return Err("Invalid guide stream".into());
    }
    let start = MAGIC.len() + INVENTORY;
    check_inventory(&bytes[MAGIC.len()..start])?;
    let (meshes, mut hair) = bytes[..END].split_at_mut(GUIDE_START);
    let surface = meshes[SKIN_START..].as_chunks::<12>().0;
    let (skin, rest) = surface.split_at(VERTICES);
    let faces = &rest[..TRIANGLES];
    let lookup = encode.then(|| {
        faces
            .iter()
            .enumerate()
            .map(|(i, &t)| (t, i as u32))
            .collect()
    });
    for (n, points) in BANKS {
        let count = n * points;
        let raw = hair
            .split_off_mut(..16 * count + 24 * n)
            .ok_or("Truncated guide bank")?;
        let (positions, raw) = raw.split_at_mut(12 * count);
        let (radii, raw) = raw.split_at_mut(4 * count);
        let (ids, weights) = raw.split_at_mut(12 * n);
        let positions = positions.as_chunks_mut::<12>().0;
        let radii = radii.as_chunks_mut::<4>().0;
        let ids = ids.as_chunks_mut::<12>().0;
        let weights = weights.as_chunks_mut::<12>().0;
        if !encode {
            anchors(ids, faces, None)?;
        }
        match points {
            7 => strands(skin, ids, weights, positions, radii, BODY, encode)?,
            9 => strands(skin, ids, weights, positions, radii, BROW, encode)?,
            10 => strands(skin, ids, weights, positions, radii, LASH, encode)?,
            _ => return Err("Invalid sample count".into()),
        }
        if encode {
            anchors(ids, faces, lookup.as_ref())?;
        }
    }
    if !hair.is_empty() {
        return Err("Unexpected guide data".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(words: [u32; 3]) -> Row {
        words
            .map(u32::to_le_bytes)
            .as_flattened()
            .try_into()
            .unwrap()
    }

    fn xyz(point: Point) -> Row {
        row(point.map(f32::to_bits))
    }

    #[test]
    fn attachment_expansion_preserves_winding_and_checks_padding() {
        let faces = [row([0, 1, 2]), row([1, 0, 3])];
        let lookup = HashMap::from([(faces[0], 0), (faces[1], 1)]);
        let original = [faces[1], faces[1], faces[0], faces[1]];
        let mut ids = original;
        anchors(&mut ids, &faces, Some(&lookup)).unwrap();
        assert_eq!(triplet(ids[0]), [1, 1, 0]);
        assert_eq!(triplet(ids[1]), [1, 0, 0]);
        let mut bad = ids;
        bad[3][11] = 1;
        assert!(anchors(&mut bad, &faces, None).is_err());
        bad = ids;
        bad[0][0] = 2;
        assert!(anchors(&mut bad, &faces, None).is_err());
        anchors(&mut ids, &faces, None).unwrap();
        assert_eq!(ids, original);
        ids[1] = row([2, 1, 0]);
        assert!(anchors(&mut ids, &faces, Some(&lookup)).is_err());
    }

    fn check_bank<const N: usize>(taper: [f32; N]) {
        let skin = [xyz([0.; 3]), xyz([1., 0., 0.]), xyz([0., 1., 0.])];
        let ids = [row([0, 1, 2]), row([2, 0, 1])];
        let mut weights = [xyz([0.25, 0.25, 0.5]), xyz([0.5, 0., 0.5_f32.next_up()])];
        let mut positions = Vec::new();
        let mut radii = Vec::new();
        for (j, radius) in [0.00001_f32, 0.00003].into_iter().enumerate() {
            for (i, &factor) in taper.iter().enumerate() {
                let t = i as f32 / (N - 1) as f32;
                positions.push(xyz([0.25 + j as f32 * 0.25 + 0.01 * t, 0.5 + t * t, -t]));
                let r = (radius * factor).to_bits() + u32::from(i != 0 && j == 1);
                radii.push(r.to_le_bytes());
            }
        }
        let original = (positions.clone(), radii.clone(), weights);
        strands(
            &skin,
            &ids,
            &mut weights,
            &mut positions,
            &mut radii,
            taper,
            true,
        )
        .unwrap();
        assert_eq!(triplet(positions[0]), [0, 0, 1 << 31]);
        assert_eq!(triplet(weights[1])[2], 1);
        for i in 1..N {
            assert_eq!(radii[2 * i], [0; 4]);
            assert_eq!(radii[2 * i + 1], 1u32.to_le_bytes());
        }
        strands(
            &skin,
            &ids,
            &mut weights,
            &mut positions,
            &mut radii,
            taper,
            false,
        )
        .unwrap();
        assert_eq!((positions, radii, weights), original);
    }

    #[test]
    fn all_sample_counts_restore_bends_weights_taper_and_signed_zero() {
        check_bank(BODY);
        check_bank(BROW);
        check_bank(LASH);
    }

    #[test]
    fn body_extrapolation_reproduces_the_four_curve_components() {
        let control = |i: usize| {
            let t = i as f64 / 6.;
            [
                0.05 + 0.01 * t,
                0.1 - 0.03 * t * t,
                0.02 * t * (5.4 * t).sin() - 0.005 * t * (5.4 * t).cos(),
            ]
            .map(|x| x as f32)
        };
        let curve: [Point; 7] = std::array::from_fn(control);
        for i in [5, 6] {
            for k in 0..3 {
                assert!((next(&curve, i, k) - curve[i][k]).abs() < 1e-7);
            }
        }
    }

    #[test]
    fn reject_detached_roots_and_invalid_taper_in_a_finite_recipe() {
        let decode = |offset: f32, correction: i32| {
            let mut positions = [[0; 12]; 7];
            positions[0] = xyz([offset, 0., 0.]);
            let mut radii = [[0; 4]; 7];
            radii[0] = 0.00001_f32.to_le_bytes();
            radii[1] = correction.to_le_bytes();
            strands(
                &[[0; 12]; 3],
                &[row([0, 1, 2])],
                &mut [[0; 12]],
                &mut positions,
                &mut radii,
                BODY,
                false,
            )
        };
        assert!(decode(0., 4).is_ok());
        assert!(decode(0., -4).is_ok());
        assert!(decode(0.000002, 0).is_err());
        assert!(decode(0., 5).is_err());
        assert!(decode(0., -5).is_err());
    }

    #[test]
    fn reject_broken_streams_invalid_weights_and_nonfinite_samples() {
        assert!(transform(&mut [], true).is_err());
        let skin = [[0; 12]; 3];
        let face = row([0, 1, 2]);
        let mut weights = [xyz([0., 0., 1.])];
        assert!(root(&skin, row([0, 1, 3]), &mut weights[0], true).is_err());
        assert!(root(&skin, face, &mut xyz([0., 0., 0.]), true).is_err());
        assert!(root(&skin, face, &mut xyz([0., f32::NAN, 0.]), true).is_err());
        for bad in [f32::NAN, -1., f32::INFINITY] {
            let mut weights = [[0; 12]];
            let mut radii = [[0; 4]; 7];
            radii[0] = bad.to_le_bytes();
            assert!(
                strands(
                    &skin,
                    &[face],
                    &mut weights,
                    &mut [[0; 12]; 7],
                    &mut radii,
                    BODY,
                    false
                )
                .is_err()
            );
        }
    }
}
