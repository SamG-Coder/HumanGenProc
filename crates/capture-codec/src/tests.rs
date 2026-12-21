use super::*;

fn assert_round_trip(raw: &[u8], layout: &[Segment]) -> Vec<u8> {
    let frame = encode(raw, layout).unwrap();
    assert_eq!(frame, encode(raw, layout).unwrap());
    assert!(frame.len() <= raw.len() + OVERHEAD);
    assert!(decode(&frame, raw.len()).unwrap() == raw);
    frame
}

#[test]
fn literal_and_generic_streams() {
    assert_round_trip(&[], &[]);
    for n in 1..=32 {
        let data: Vec<_> = (0..n).collect();
        assert_eq!(assert_round_trip(&data, &[]).len(), n as usize + OVERHEAD);
    }
    let data = b"skin-tissue-samples".repeat(10_000);
    assert!(assert_round_trip(&data, &[]).len() < data.len() / 10);
}

#[test]
fn mixed_unaligned_ranges_preserve_all_bits() {
    let mut raw = vec![7, 3, 0];
    let mut layout = Vec::new();
    for (kind, width) in [
        (Kind::Vertex, 24),
        (Kind::Index16, 2),
        (Kind::Position, 12),
        (Kind::Correction, 12),
        (Kind::Index32, 4),
    ] {
        let offset = raw.len();
        for i in 0..20000u32 {
            let bits = [
                0,
                u32::MAX,
                1,
                0x7fc01234,
                0x7f800000,
                0x80000000,
                0xff800000,
            ];
            let row = [
                i,
                bits[i as usize % bits.len()],
                i.wrapping_mul(i),
                0x00ff3377,
                0xfefdfcff,
                0xfde1,
            ];
            let vertex = row.map(u32::to_le_bytes);
            raw.extend_from_slice(&vertex.as_flattened()[..width]);
        }
        layout.push(Segment {
            offset,
            len: raw.len() - offset,
            kind,
        });
        raw.extend_from_slice(&[0x23, 0x90]);
    }
    let frame = assert_round_trip(&raw, &layout);
    assert!(frame.len() < raw.len() / 2);
}

#[test]
fn block_boundary_and_curve_predictor() {
    let raw: Vec<_> = (0..((MAX_BLOCK + 12) / 4) as u32)
        .flat_map(|n| n.wrapping_mul(n).to_le_bytes())
        .collect();
    let frame = assert_round_trip(
        &raw,
        &[Segment {
            offset: 0,
            len: raw.len(),
            kind: Kind::Position,
        }],
    );
    assert_eq!(frame[12], CURVE);
}

#[test]
fn index_predictors_preserve_irregular_faces_and_tails() {
    let mut data = Vec::new();
    for i in 0..5000u16 {
        let a = i.wrapping_mul(13);
        let b = i.wrapping_mul(47);
        let c = i.wrapping_mul(71);
        let d = i.wrapping_mul(89);
        let a2 = if i % 59 == 0 { u16::MAX } else { a };
        data.extend([a, b, c, a2, c, d].into_iter().flat_map(u16::to_le_bytes));
    }
    for i in 0..6u16 {
        let frame = assert_round_trip(
            &data,
            &[Segment {
                offset: 0,
                len: data.len(),
                kind: Kind::Index16,
            }],
        );
        assert_eq!(frame[12], QUADS);
        data.extend_from_slice(&i.to_le_bytes());
    }
    let ids: Vec<_> = (0..=u16::MAX).flat_map(u16::to_le_bytes).collect();
    let frame = assert_round_trip(
        &ids,
        &[Segment {
            offset: 0,
            len: ids.len(),
            kind: Kind::Index16,
        }],
    );
    assert_eq!(frame[12], HIGH_WATER);
}

#[test]
fn entropy_states_and_remainders() {
    for n in 0..4 {
        let data: Vec<_> = (0..18000 + n)
            .map(|i| if i % 3 == 0 { i as u8 } else { 0 })
            .collect();
        let coded = entropy::pack(&data, data.len()).unwrap();
        let mut output = vec![0; data.len()];
        entropy::unpack(&coded, &mut output).unwrap();
        assert_eq!(output, data);
        for cut in [0, 512, 527, coded.len() - 2, coded.len() - 1] {
            assert!(entropy::unpack(&coded[..cut], &mut output).is_err());
        }
        let mut corrupt = coded.clone();
        corrupt[..2].fill(255);
        assert!(entropy::unpack(&corrupt, &mut output).is_err());
        corrupt[..512].fill(0);
        assert!(entropy::unpack(&corrupt, &mut output).is_err());
        let mut corrupt = coded.clone();
        corrupt[coded.len() - 4..].fill(0);
        assert!(entropy::unpack(&corrupt, &mut output).is_err());
    }
}

#[test]
fn rejects_invalid_layout() {
    let seg = |offset, len| Segment {
        offset,
        len,
        kind: Kind::Position,
    };
    for layout in [
        vec![seg(0, 13)],
        vec![seg(30, 12)],
        vec![seg(usize::MAX, 12)],
        vec![seg(0, 24), seg(12, 12)],
        vec![seg(24, 12), seg(0, 12)],
    ] {
        assert!(encode(&[0; 36], &layout).is_err());
    }
}

#[test]
fn rejects_corruption_and_size_mismatch() {
    let frame = encode(&[42; 1024], &[]).unwrap();
    for n in [0, 1023, 1025, MAX_SIZE + 1, usize::MAX] {
        assert!(decode(&frame, n).is_err());
    }
    for i in 0..frame.len() {
        assert!(decode(&frame[..i], 1024).is_err());
        let mut bad = frame.clone();
        bad[i] ^= 1;
        assert!(decode(&bad, 1024).is_err());
    }
}

// Exercise structural checks even with an intact checksum.
#[test]
fn rejects_invalid_blocks() {
    let reject = |tag, len: u32, coded: u32, payload: &[u8]| {
        let mut frame = MAGIC.to_vec();
        frame.extend_from_slice(&1024u32.to_le_bytes());
        frame.push(tag);
        frame.extend_from_slice(&len.to_le_bytes());
        frame.extend_from_slice(&coded.to_le_bytes());
        frame.extend_from_slice(payload);
        frame.extend_from_slice(&XxHash64::oneshot(0, &frame).to_le_bytes());
        assert!(decode(&frame, 1024).is_err());
    };
    reject(255, 1024, 0, &[0]);
    reject(BYTES, 0, 0, &[0]);
    reject(BYTES, 1025, 0, &[0]);
    reject(BYTES, 1024, 0, &[0, 1]);
    reject(BYTES, 1024, 1025, &[]);
    reject(VERTEX, 1024, 0, &[0]);
    reject(POSITION, u32::MAX, 0, &[0]);
    reject(BYTES, 1024, 3, &[0, 0, 0]);
    reject(BYTES, 1024, 1, &[0]);
    reject(BYTES, 1024, entropy::FLAG | 528, &[0; 528]);
}

#[test]
fn enforces_block_count_even_with_valid_checksum() {
    let mut frame = MAGIC.to_vec();
    let len = 32 * (MAX_BLOCKS + 1);
    frame.extend_from_slice(&(len as u32).to_le_bytes());
    for _ in 0..=MAX_BLOCKS {
        frame.push(BYTES);
        frame.extend_from_slice(&32u32.to_le_bytes());
        frame.extend_from_slice(&0u32.to_le_bytes());
        frame.push(42);
    }
    frame.extend_from_slice(&XxHash64::oneshot(0, &frame).to_le_bytes());
    assert!(
        decode(&frame, len)
            .unwrap_err()
            .contains("Excess capture blocks")
    );
}

#[test]
fn procedural_and_irregular_pages_share_the_same_verified_frame() {
    let mut raw = Vec::new();
    let mut controls = ControlPoints::new();
    let mut layout = Vec::new();
    for regular in [true, false] {
        let start = raw.len();
        let mut triangles = vec![];
        for patch in 0..160u16 {
            let origin = patch as f32 / 32.;
            for id in 0..7 {
                let point = [origin + (id as f32 * 0.0001), 0.3, 0.8];
                if regular && [0, 4, 6].contains(&id) {
                    controls.insert(point.map(f32::to_bits), point);
                }
                raw.extend(point.into_iter().flat_map(f32::to_le_bytes));
                raw.extend([3, 240, 127, 0, 86, 52, 41, 0, 67, 255, 0, 0]);
            }
            let ids: &[u16] = if regular {
                &[0, 1, 2, 0, 2, 3, 4, 5, 2, 4, 2, 1, 6, 3, 2, 6, 2, 5]
            } else {
                &[0, 1, 2, 1, 3, 4, 2, 5, 6]
            };
            triangles.extend(ids.iter().flat_map(|i| (patch * 7 + i).to_le_bytes()));
        }
        // Include a literal triangle, followed by a two-byte alignment pad.
        triangles.extend([0u16, 1, 2].into_iter().flat_map(u16::to_le_bytes));
        let split = raw.len();
        raw.extend(triangles);
        layout.push((start..split, split..raw.len()));
        raw.extend([0, 0]);
    }
    let (frame, stats) = encode_pages(&raw, layout.clone(), &controls, false).unwrap();
    assert_eq!(stats.parent_faces, 160);
    assert_eq!(stats.controls, 480);
    assert_eq!(stats.generated_vertices, 1120);
    assert_eq!(decode(&frame, raw.len()).unwrap(), raw);
    assert_eq!(
        encode_pages(&raw, layout.clone(), &controls, false)
            .unwrap()
            .0,
        frame
    );
    // Malformed records with a valid outer checksum must still fail closed.
    for change in [12, 16, 20, 21] {
        let mut corrupt = frame[..frame.len() - 8].to_vec();
        corrupt[change..change + 4].fill(255);
        corrupt.extend(XxHash64::oneshot(0, &corrupt).to_le_bytes());
        assert!(decode(&corrupt, raw.len()).is_err());
    }
    *raw.last_mut().unwrap() = 1;
    assert!(encode_pages(&raw, layout, &controls, false).is_err());
}

#[test]
fn rigid_pages_replay_opaque_materials_and_accept_legacy_vertices() {
    let mut raw = Vec::new();
    for i in 0..600 {
        for x in [(i % 20) as f32, (i / 20) as f32, 0.] {
            raw.extend(x.to_le_bytes());
        }
        raw.extend([0, 0, 127, 0, 181, 148, 107, 255, 173, 255, 0, 0]);
    }
    let split = raw.len();
    raw.extend((0u16..600).flat_map(u16::to_le_bytes));
    let layout = [(0..split, split..raw.len())];
    let empty = ControlPoints::new();
    let (frame, stats) = encode_pages(&raw, layout.clone(), &empty, true).unwrap();
    assert_eq!(stats.bone_vertices, 600);
    assert_eq!(stats.ramp_vertices, 600);
    assert_eq!(decode(&frame, raw.len()).unwrap(), raw);
    let legacy = |mut bytes: Vec<u8>| {
        bytes[..8].copy_from_slice(surfaces::LEGACY);
        bytes.truncate(bytes.len() - 8);
        bytes.extend(XxHash64::oneshot(0, &bytes).to_le_bytes());
        bytes
    };
    assert!(decode(&legacy(frame), raw.len()).is_err());
    // Reserved material codes force the previous attribute representation.
    raw[21] = 0;
    let (frame, stats) = encode_pages(&raw, layout, &empty, false).unwrap();
    assert_eq!(stats.ramp_vertices, 0);
    assert_eq!(decode(&legacy(frame), raw.len()).unwrap(), raw);
}
