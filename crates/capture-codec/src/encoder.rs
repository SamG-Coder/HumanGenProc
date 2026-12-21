use super::*;

fn pack_indices(source: &[u8], planes: &mut [u8]) {
    let (lo, hi) = planes.split_at_mut(source.len() / 2);
    // A newly encountered corner typically introduces exactly the next ID.
    // Reused vertices encode their distance behind that ID, often just 1..5.
    let mut next = 0u16;
    for (i, &word) in source.as_chunks::<2>().0.iter().enumerate() {
        let code = next.wrapping_sub(u16::from_le_bytes(word));
        [lo[i], hi[i]] = code.to_le_bytes();
        next = next.wrapping_add(u16::from(code == 0));
    }
}

// Many anatomical surfaces consist of pairs (a,b,c), (a,c,d).
// Keep deviations in their own stream, so arbitrary irregular triangles
// remain bit-exact, including at mesh boundaries.
fn pack_quads(source: &[u8], planes: &mut [u8]) {
    let (lo, hi) = planes.split_at_mut(source.len() / 2);
    let (quads, tail) = source.as_chunks::<12>();
    let start = quads.len() * 4;
    let mut next = 0u16;
    let mut put = |i: usize, v: u16| {
        [lo[i], hi[i]] = v.to_le_bytes();
    };
    for (i, row) in quads.iter().enumerate() {
        let read = |j: usize| u16::from_le_bytes([row[2 * j], row[2 * j + 1]]);
        for (k, j) in [0, 1, 2, 5].into_iter().enumerate() {
            let code = next.wrapping_sub(read(j));
            put(4 * i + k, code);
            next = next.max(read(j).saturating_add(1));
        }
        put(start + i * 2, read(3).wrapping_sub(read(0)));
        put(start + i * 2 + 1, read(4).wrapping_sub(read(2)));
    }
    for (i, &word) in tail.as_chunks::<2>().0.iter().enumerate() {
        put(quads.len() * 6 + i, u16::from_le_bytes(word));
    }
}

pub(super) fn pack_words<const N: usize, const ORDER: u8>(source: &[u8], planes: &mut [u8]) {
    let count = source.len() / N;
    for (lane, dst) in planes.chunks_exact_mut(count * 4).enumerate() {
        let mut prev = 0u32;
        let mut delta = 0u32;
        let offset = lane * 4;
        for (i, row) in source.as_chunks::<N>().0.iter().enumerate() {
            let word = u32::from_le_bytes(row[offset..offset + 4].try_into().unwrap());
            let step = if ORDER == 0 {
                word
            } else {
                word.wrapping_sub(prev)
            };
            let diff = if ORDER == 2 {
                step.wrapping_sub(delta)
            } else {
                step
            };
            let zigzag = (diff << 1) ^ ((diff as i32 >> 31) as u32);
            [
                dst[i],
                dst[count + i],
                dst[2 * count + i],
                dst[3 * count + i],
            ] = zigzag.to_le_bytes();
            prev = word;
            delta = step;
        }
    }
}

pub(super) fn pack_vertex<const ORDER: u8, const NORMALS: bool>(
    source: &[u8],
    planes: &mut [u8],
    direct_material: bool,
) {
    let (positions, attributes) = planes.split_at_mut(source.len() / 2);
    pack_words::<24, ORDER>(source, positions);
    for (lane, dst) in attributes.chunks_exact_mut(source.len() / 24).enumerate() {
        let mut prev = 0u8;
        for (row, out) in source.as_chunks::<24>().0.iter().zip(dst) {
            let mut word = row[12 + lane];
            if !direct_material && (lane == 4 || lane == 6) {
                word = word.wrapping_sub(row[17]);
            }
            *out = if (NORMALS && lane < 3) || (direct_material && lane >= 4) {
                word
            } else {
                word.wrapping_sub(prev)
            };
            prev = word;
        }
    }
}

pub(super) fn write_plane(src: &[u8], dst: &mut Vec<u8>) {
    if src.iter().all(|&b| b == src[0]) {
        dst.extend_from_slice(&0u32.to_le_bytes());
        dst.push(src[0]);
        return;
    }
    let compressed = lz4_flex::block::compress(src);
    let data = if compressed.len() < src.len() {
        &compressed
    } else {
        src
    };
    if let Some(ans) = entropy::pack(src, data.len() - data.len() / 16) {
        dst.extend_from_slice(&(ans.len() as u32 | entropy::FLAG).to_le_bytes());
        dst.extend_from_slice(&ans);
        return;
    }
    dst.extend_from_slice(&(data.len() as u32).to_le_bytes());
    dst.extend_from_slice(data);
}

pub(super) fn block(src: &[u8], tag: u8) -> Vec<u8> {
    let mut result = Vec::new();
    result.push(tag);
    result.extend_from_slice(&(src.len() as u32).to_le_bytes());
    if tag == BYTES {
        write_plane(src, &mut result);
        return result;
    }
    let mut planes = vec![0; src.len()];
    match tag {
        VERTEX => pack_vertex::<1, false>(src, &mut planes, false),
        POSITION => pack_words::<12, 1>(src, &mut planes),
        CURVE => pack_words::<12, 2>(src, &mut planes),
        CORRECTION => pack_words::<12, 0>(src, &mut planes),
        WORD => pack_words::<4, 1>(src, &mut planes),
        HIGH_WATER => pack_indices(src, &mut planes),
        QUADS => pack_quads(src, &mut planes),
        _ => unreachable!(),
    }
    for plane in planes.chunks_exact(src.len() / stride(tag).unwrap()) {
        write_plane(plane, &mut result);
    }
    result
}

/// Encode a capture from ordered, non-overlapping byte ranges. Unspecified
/// gaps and files with empty layouts are treated as generic byte streams.
pub fn encode(raw: &[u8], layout: &[Segment]) -> Result<Vec<u8>, String> {
    if raw.len() > MAX_SIZE || layout.len() > MAX_BLOCKS {
        return Err("Oversized capture".into());
    }
    let mut frame = Vec::with_capacity(raw.len() + OVERHEAD);
    frame.extend_from_slice(MAGIC);
    frame.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    let mut blocks = 0;
    let mut append = |data: &[u8], transform: u8| -> Result<(), String> {
        for src in data.chunks(MAX_BLOCK) {
            blocks += 1;
            if blocks > MAX_BLOCKS {
                return Err("Too many capture blocks".into());
            }
            let mut best = block(src, transform);
            if transform == POSITION {
                // Adjacent points in long guide curves often have very
                // similar steps. Retain curvature only when it helps.
                let curve = block(src, CURVE);
                if curve.len() < best.len() {
                    best = curve;
                }
            }
            if transform == HIGH_WATER {
                let pairs = block(src, QUADS);
                if pairs.len() < best.len() {
                    best = pairs;
                }
            }
            if transform != BYTES && best.len() >= src.len() {
                best = block(src, BYTES);
            }
            frame.extend_from_slice(&best);
        }
        Ok(())
    };
    let mut offset = 0;
    for &seg in layout {
        let tag = match seg.kind {
            Kind::Vertex => VERTEX,
            Kind::Index16 => HIGH_WATER,
            Kind::Position => POSITION,
            Kind::Index32 => WORD,
            Kind::Correction => CORRECTION,
        };
        let end = seg
            .offset
            .checked_add(seg.len)
            .ok_or("Capture range overflow")?;
        if seg.offset < offset || end > raw.len() || !seg.len.is_multiple_of(stride(tag)?) {
            return Err("Invalid or overlapping capture range".into());
        }
        append(&raw[offset..seg.offset], BYTES)?;
        append(&raw[seg.offset..end], tag)?;
        offset = end;
    }
    append(&raw[offset..], BYTES)?;
    if frame.len() - 12 >= raw.len() {
        frame.truncate(12);
        frame.extend_from_slice(raw);
    }
    frame.extend_from_slice(&XxHash64::oneshot(0, &frame).to_le_bytes());
    Ok(frame)
}
