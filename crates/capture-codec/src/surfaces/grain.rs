//! Predict the three packed "Rest grain" offsets on subdivided surfaces.
//! The point attribute follows linear interpolation of the original cage.
//! The vertex itself follows Catmull-Clark. Their difference is measured
//! against the final corrected XYZ, with one displacement unit per 1/256 mm.
//! Retain an XOR correction for every component and both spare bits.

use super::{Point, patches::Face};

const SHADERS: std::ops::RangeInclusive<u8> = 17..=32;

pub(super) fn present(vertices: &[u8]) -> bool {
    vertices
        .as_chunks::<24>()
        .0
        .iter()
        .any(|row| SHADERS.contains(&row[19]))
}

// Quantise in half units so truncation keeps the tie bit. Arithmetic
// shift rounds negative half-steps down. Add one first for positive
// half-steps to round ties away from zero, matching f32::round.
fn offset(delta: f32) -> u32 {
    let halves = ((delta * 512_000.) as i32).clamp(-1024, 1022);
    ((halves + i32::from(halves >= 0)) >> 1) as u32 & 1023
}

fn apply(row: &mut [u8; 24], rest: Point, original: Point) {
    let words = row.as_chunks_mut::<4>().0;
    let mut displacement = 0;
    for axis in 0..3 {
        let actual = if original == [0.; 3] {
            f32::from_le_bytes(words[axis])
        } else {
            original[axis]
        };
        displacement |= offset(rest[axis] - actual) << (10 * axis);
    }
    words[5] = (u32::from_le_bytes(words[5]) ^ displacement).to_le_bytes();
}

/// Call only after subdivision::generate checks all cage IDs and roles.
/// Reuse the page's byte-plane scratch for shared corners and edges.
/// Literal vertices without a parent patch keep their original word.
pub(super) fn transform(
    vertices: &mut [u8],
    control: &[Point],
    faces: &[Face],
    seen: &mut [u8],
    original: &[Point],
) {
    let rows = vertices.as_chunks_mut::<24>().0;
    seen.fill(0);
    let mut visit = |id: u16, rest: Point| {
        let i = usize::from(id);
        if seen[i] == 0 {
            seen[i] = 1;
            if SHADERS.contains(&rows[i][19]) {
                apply(
                    &mut rows[i],
                    rest,
                    original.get(i).copied().unwrap_or_default(),
                );
            }
        }
    };
    for face in faces {
        let points = face.corners.map(|id| control[usize::from(id)]);
        for k in 0..3 {
            visit(face.corners[k], points[k]);
            let edge =
                std::array::from_fn(|axis| (points[k][axis] + points[(k + 1) % 3][axis]) * 0.5);
            visit(face.edges[k], edge);
        }
        // Keep the ordered f32 products. Summing first and then dividing
        // can change the rounded offset at a half-unit threshold.
        let [a, b, c] = points;
        let centre = std::array::from_fn(|axis| {
            (a[axis] * (1. / 3.) + b[axis] * (1. / 3.)) + c[axis] * (1. / 3.)
        });
        visit(face.centre, centre);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::surfaces::{
        ADJOIN, BONE, COMPACT, ControlPoints, GRAIN, HIGH_WATER, MAGIC, MATERIAL, QUADS, SUBDIVIDE,
        decode, encode_pages,
    };

    #[test]
    fn packed_offsets_match_rounding_at_every_half_step() {
        let check = |delta: f32| {
            let expected = (delta * 256_000.).round().clamp(-512., 511.) as i32;
            assert_eq!(offset(delta), expected as u32 & 1023, "{delta:?}");
        };
        for whole in -513..=511 {
            let tie = (whole as f32 + 0.5) / 256_000.;
            for delta in [tie.next_down(), tie, tie.next_up()] {
                check(delta);
            }
        }
        for delta in [
            0.,
            -0.,
            f32::MIN,
            f32::MAX,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            check(delta);
        }
    }

    #[test]
    fn shared_edges_use_the_unsmoothed_cage_once() {
        let faces = [
            Face {
                corners: [0, 1, 2],
                edges: [4, 5, 6],
                centre: 7,
                flips: 0,
            },
            Face {
                corners: [1, 0, 3],
                edges: [4, 8, 9],
                centre: 10,
                flips: 3,
            },
        ];
        let mut controls = [[0.; 3]; 12];
        controls[0] = [1.5, 0.003, 0.];
        controls[1] = [1.43822, 0., -0.003];
        controls[2] = [1.65122, 0., 0.];
        controls[3] = [0., 0., 0.003];
        let mut rows = [[0u8; 24]; 12];
        const WORD: u32 = 0xcafe_1337;
        for row in &mut rows {
            row[19] = 17;
            row[20..].copy_from_slice(&WORD.to_le_bytes());
        }
        rows[1][19] = 32;
        rows[2][19] = 16;
        rows[5][19] = 33;
        rows[4][..4].copy_from_slice(&1.46911_f32.to_le_bytes());
        // The ordered weighted products yield +1 in X. Summing the three
        // coordinates before division would round the displacement to zero.
        rows[7][..4].copy_from_slice(&1.529_811_4_f32.to_le_bytes());
        let original = rows;
        let mut seen = [7; 12];
        transform(rows.as_flattened_mut(), &controls, &faces, &mut seen, &[]);
        let prediction = |i: usize| u32::from_le_bytes(rows[i][20..].try_into().unwrap()) ^ WORD;
        assert_eq!(prediction(0), 511 | (511 << 10));
        assert_eq!(prediction(1), 511 | (512 << 20));
        assert_eq!(prediction(4), (384 << 10) | (640 << 20));
        assert_eq!(prediction(7), 1 | (256 << 10) | (768 << 20));
        for i in [2, 5, 11] {
            assert_eq!(rows[i], original[i]); // Other classes and a literal vertex.
        }
        transform(rows.as_flattened_mut(), &controls, &faces, &mut seen, &[]);
        assert_eq!(rows, original);
    }

    fn fixture(shader: bool, material: bool) -> (Vec<u8>, Vec<u8>) {
        let mut raw = Vec::new();
        let mut controls = ControlPoints::new();
        let mut indices = Vec::new();
        // Three corners, three edge midpoints and a centre in GPU first-use
        // order. Offset the source to exercise the final position corrections.
        let patch_xy = [(0, 0), (3, 0), (2, 2), (0, 3), (6, 0), (3, 3), (0, 6)];
        for patch in 0..32u16 {
            let x = patch as f32 / 32.;
            for (i, (u, v)) in patch_xy.into_iter().enumerate() {
                let point = [x + 0.001 * u as f32, 0.25 + 0.001 * v as f32, 0.5];
                if matches!(i, 0 | 4 | 6) {
                    controls.insert(point.map(f32::to_bits), [point[0], point[1], 0.501]);
                }
                raw.extend(point.into_iter().flat_map(f32::to_le_bytes));
                let class = if shader && i != 3 { 19 } else { 16 };
                raw.extend([0, 0, 127, 0, 32, 7, 99, class, 45, 93, 128, 255]);
            }
            for id in [0, 1, 2, 0, 2, 3, 4, 5, 2, 4, 2, 1, 6, 3, 2, 6, 2, 5] {
                indices.extend((patch * 7 + id).to_le_bytes());
            }
        }
        if !material {
            raw[19] = 255;
            raw[21] = 0; // Reserved material code selects the ordinary channel transform.
        }
        let split = raw.len();
        raw.extend(indices);
        let (frame, stats) =
            encode_pages(&raw, [(0..split, split..raw.len())], &controls, false).unwrap();
        let registered = |f: crate::Projection<'_>| {
            crate::encode_registered_pages(&raw, [(0..split, split..raw.len())], &controls, f)
        };
        let project = |[x, y, z]: [f32; 3]| {
            if x < 0.4 {
                [x, y, z - 0.001]
            } else {
                [x, y, z]
            }
        };
        let (moved, _) = registered(&project).unwrap();
        assert!(
            crate::decode(&moved, raw.len())
                .unwrap_err()
                .contains("Missing registration")
        );
        assert_eq!(
            crate::decode_with(&moved, raw.len(), Some(&project)).unwrap(),
            raw
        );
        assert_eq!(registered(&|p| p).unwrap().0, frame);
        assert!(registered(&|_| [f32::NAN; 3]).is_err());
        assert!(registered(&|_| [0.; 3]).is_err());
        assert_eq!(stats.parent_faces, 32);
        assert_eq!(&frame[..8], MAGIC);
        assert_eq!(crate::decode(&frame, raw.len()).unwrap(), raw);
        (raw, frame[12..frame.len() - 8].to_vec())
    }

    #[test]
    fn mixed_materials_and_old_subdivision_pages_roundtrip() {
        for material in [false, true] {
            let (_, payload) = fixture(true, material);
            assert_eq!(
                payload[8],
                SUBDIVIDE | GRAIN | if material { MATERIAL } else { 0 }
            );
        }
        let (raw, mut payload) = fixture(false, false);
        assert_eq!(payload[8], SUBDIVIDE);
        assert_eq!(decode(&payload, raw.len(), true, None).unwrap(), raw);
        payload[8] |= GRAIN;
        assert_eq!(
            decode(&payload, raw.len(), false, None).unwrap_err(),
            "Grain program has no shader vertices"
        );
    }

    #[test]
    fn rejects_grain_without_a_compatible_cage() {
        for (mode, legacy) in [
            (HIGH_WATER, false),
            (QUADS, false),
            (ADJOIN, false),
            (SUBDIVIDE | BONE, false),
            (SUBDIVIDE | COMPACT | MATERIAL, false),
            (SUBDIVIDE, true),
        ] {
            let page = [1, 0, 0, 0, 6, 0, 0, 0, mode | GRAIN];
            assert_eq!(
                decode(&page, 32, legacy, None).unwrap_err(),
                "Invalid surface program flags"
            );
        }
    }
}
