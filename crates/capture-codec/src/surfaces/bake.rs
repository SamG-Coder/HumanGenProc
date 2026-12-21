use super::*;
use crate::{
    MAX_SIZE, OVERHEAD, XxHash64,
    encoder::{block, pack_vertex, pack_words, write_plane},
};
use std::{collections::HashMap, ops::Range};

/// A refined control vertex's XYZ bits identify its source position. The
/// table is used only at build time. GPU page boundaries remap vertex IDs.
pub type ControlPoints = HashMap<[u32; 3], Point>;

#[derive(Default, Debug)]
pub struct PageStats {
    pub vertices: usize,
    pub controls: usize,
    pub parent_faces: usize,
    pub generated_vertices: usize,
    pub normal_bytes: usize,
}

fn encode_controls(
    frame: &mut Vec<u8>,
    faces: &[patches::Face],
    points: &[Option<Point>],
    stats: &mut PageStats,
) -> Result<Vec<Point>, String> {
    let mut control = vec![[0.; 3]; points.len()];
    let mut coordinates = Vec::new();
    for (i, active) in corners(faces, points.len()).into_iter().enumerate() {
        if active {
            let point = points[i].ok_or("Missing source control point")?;
            control[i] = point;
            for x in point {
                coordinates.extend_from_slice(&x.to_le_bytes());
            }
        }
    }
    let mut lanes = vec![0; coordinates.len()];
    pack_words::<12, 1>(&coordinates, &mut lanes);
    for lane in lanes.chunks_exact(lanes.len() / 12) {
        write_plane(lane, frame);
    }
    let predicted = subdivision::generate(&control, faces, points.len())?;
    stats.parent_faces += faces.len();
    stats.controls += coordinates.len() / 12;
    let mut generated = vec![false; points.len()];
    for f in faces {
        for &v in f.corners.iter().chain(f.edges.iter()).chain([&f.centre]) {
            generated[v as usize] = true;
        }
    }
    stats.generated_vertices += generated.into_iter().filter(|&v| v).count();
    Ok(predicted)
}

fn page(
    frame: &mut Vec<u8>,
    vertices: &[u8],
    indices: &[u8],
    control: &ControlPoints,
    stats: &mut PageStats,
) -> Result<(), String> {
    let mut rows = vertices.to_vec();
    normals::transform(&mut rows, indices, true)?;
    let n = rows.len() / 24;
    stats.vertices += n;
    frame.extend_from_slice(&(n as u32).to_le_bytes());
    frame.extend_from_slice(&(indices.len() as u32).to_le_bytes());
    let mut lanes = vec![0; rows.len()];
    let mut source = Vec::new();
    let mut patches = None;
    if !control.is_empty() {
        source = rows
            .as_chunks::<24>()
            .0
            .iter()
            .map(|row| {
                let key = std::array::from_fn(|i| u32::from_le_bytes(row.as_chunks::<4>().0[i]));
                control.get(&key).copied()
            })
            .collect();
        let available: Vec<_> = source.iter().map(Option::is_some).collect();
        if available.iter().any(|&v| v) {
            patches = patches::encode(indices, &available);
        }
    }
    if let Some((program, faces)) = patches {
        frame.push(SUBDIVIDE);
        frame.extend_from_slice(&program);
        let predicted = encode_controls(frame, &faces, &source, stats)?;
        correct(&mut rows, &predicted, true);
        pack_vertex::<0, true>(&rows, &mut lanes);
    } else {
        let regular = block(indices, HIGH_WATER);
        let pairs = block(indices, QUADS);
        let chosen = if pairs.len() < regular.len() {
            pairs
        } else {
            regular
        };
        // Length is already present in the page header.
        frame.push(chosen[0]);
        frame.extend_from_slice(&chosen[5..]);
        pack_vertex::<1, true>(&rows, &mut lanes);
    }
    for (i, lane) in lanes.chunks_exact(n).enumerate() {
        let start = frame.len();
        write_plane(lane, frame);
        if (12..16).contains(&i) {
            stats.normal_bytes += frame.len() - start;
        }
    }
    Ok(())
}

/// Derive a sequence of page-local reconstruction programs. Use the ordinary
/// literal frame when a very small page would expand. Byte ranges exclude the
/// mandatory zero padding at the end of unaligned triangle arrays.
pub fn encode_pages(
    raw: &[u8],
    pages: impl IntoIterator<Item = (Range<usize>, Range<usize>)>,
    control: &ControlPoints,
) -> Result<(Vec<u8>, PageStats), String> {
    if raw.is_empty() || raw.len() > MAX_SIZE {
        return Err("Invalid page stream size".into());
    }
    let mut frame = MAGIC.to_vec();
    frame.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    let mut cursor = 0;
    let mut stats = PageStats::default();
    for (i, (v, t)) in pages.into_iter().enumerate() {
        if i >= MAX_BLOCKS
            || v.start != cursor
            || v.end != t.start
            || t.end > raw.len()
            || !(24..=MAX_BLOCK).contains(&v.len())
            || !v.len().is_multiple_of(24)
            || !(6..=MAX_BLOCK).contains(&t.len())
            || !t.len().is_multiple_of(6)
        {
            return Err("Invalid GPU page ranges".into());
        }
        cursor = t.end.next_multiple_of(4);
        if !raw
            .get(t.end..cursor)
            .is_some_and(|pad| pad.iter().all(|&v| v == 0))
        {
            return Err("Invalid GPU page padding".into());
        }
        page(&mut frame, &raw[v], &raw[t], control, &mut stats)?;
    }
    if cursor != raw.len() {
        return Err("Missing GPU pages".into());
    }
    if frame.len() + 8 >= raw.len() + OVERHEAD {
        return Ok((crate::encode(raw, &[])?, PageStats::default()));
    }
    frame.extend_from_slice(&XxHash64::oneshot(0, &frame).to_le_bytes());
    Ok((frame, stats))
}
