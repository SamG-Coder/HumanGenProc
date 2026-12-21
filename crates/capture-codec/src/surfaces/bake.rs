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
    pub bone_vertices: usize,
    pub ramp_vertices: usize,
    pub optical_vertices: usize,
    pub material_bytes: usize,
    pub index_bytes: usize,
    pub adjacency_pages: usize,
    pub adjacent_faces: usize,
    pub position_bytes: usize,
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
    stats.parent_faces += faces.len();
    stats.controls += coordinates.len() / 12;
    let mut generated = vec![false; points.len()];
    for f in faces {
        for &v in f.corners.iter().chain(f.edges.iter()).chain([&f.centre]) {
            generated[v as usize] = true;
        }
    }
    stats.generated_vertices += generated.into_iter().filter(|&v| v).count();
    Ok(control)
}

fn page(
    frame: &mut Vec<u8>,
    vertices: &[u8],
    indices: &[u8],
    control: &ControlPoints,
    rigid: bool,
    stats: &mut PageStats,
    project: Option<crate::Projection<'_>>,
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
    let material = materials::supports(&rows);
    let mut flags = 0;
    if material {
        flags = MATERIAL;
        materials::transform(&mut rows, true)?;
        let mut complete = true;
        for r in rows.as_chunks::<24>().0 {
            if r[19] != 255 || r[21] != 0 {
                complete = false;
            } else if r[20] & 128 != 0 {
                stats.optical_vertices += 1;
            } else {
                stats.ramp_vertices += 1;
            }
        }
        if complete {
            flags |= COMPACT;
        }
    }
    if let Some((program, faces)) = patches {
        if grain::present(&rows) {
            flags |= GRAIN;
        }
        let opcode = frame.len();
        frame.push(SUBDIVIDE | flags);
        stats.index_bytes += program.len();
        frame.extend_from_slice(&program);
        let control = encode_controls(frame, &faces, &source, stats)?;
        let mut predicted = subdivision::generate(&control, &faces, n)?;
        let original = if let Some(project) = project {
            project_positions(&mut predicted, project)?
        } else {
            Vec::new()
        };
        if !original.is_empty() {
            frame[opcode] = REGISTERED | flags;
        }
        if flags & GRAIN != 0 {
            grain::transform(&mut rows, &control, &faces, &mut lanes[..n], &original);
        }
        correct(&mut rows, &predicted, true);
        pack_vertex::<0, true>(&rows, &mut lanes, material);
    } else {
        let regular = block(indices, HIGH_WATER);
        let pairs = block(indices, QUADS);
        let chosen = if pairs.len() < regular.len() {
            pairs
        } else {
            regular
        };
        // Draw headers already contain the length. Keep the shortest
        // bit-exact program, including the cost of its plane headers.
        let (adjacent, shared) = adjacency::encode(indices);
        let (mode, program) = if adjacent.len() < chosen.len() - 5 {
            stats.adjacency_pages += 1;
            stats.adjacent_faces += shared;
            (ADJOIN, adjacent.as_slice())
        } else {
            (chosen[0], &chosen[5..])
        };
        frame.push(mode | flags | if rigid { BONE } else { 0 });
        stats.index_bytes += program.len();
        frame.extend_from_slice(program);
        if rigid {
            bones::transform(&mut rows, indices, true)?;
            stats.bone_vertices += n;
            pack_vertex::<0, true>(&rows, &mut lanes, material);
        } else {
            pack_vertex::<1, true>(&rows, &mut lanes, material);
        }
    }
    for (i, lane) in lanes.chunks_exact(n).enumerate() {
        if flags & COMPACT != 0 && implicit(i).is_some() {
            continue;
        }
        let start = frame.len();
        write_plane(lane, frame);
        let bytes = frame.len() - start;
        match i {
            0..12 => stats.position_bytes += bytes,
            12..16 => stats.normal_bytes += bytes,
            _ => stats.material_bytes += bytes,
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
    rigid: bool,
) -> Result<(Vec<u8>, PageStats), String> {
    encode_pages_inner(raw, pages, control, rigid, None)
}

/// Use the same field that registers the evaluated surface to predict
/// subdivision points. Exact corrections include any triangle-area guards.
pub fn encode_registered_pages(
    raw: &[u8],
    pages: impl IntoIterator<Item = (Range<usize>, Range<usize>)>,
    control: &ControlPoints,
    project: crate::Projection<'_>,
) -> Result<(Vec<u8>, PageStats), String> {
    encode_pages_inner(raw, pages, control, false, Some(project))
}

fn encode_pages_inner(
    raw: &[u8],
    pages: impl IntoIterator<Item = (Range<usize>, Range<usize>)>,
    control: &ControlPoints,
    rigid: bool,
    project: Option<crate::Projection<'_>>,
) -> Result<(Vec<u8>, PageStats), String> {
    if raw.is_empty() || raw.len() > MAX_SIZE {
        return Err("Invalid page stream size".into());
    }
    if rigid && !control.is_empty() {
        return Err("Rigid pages cannot also use subdivision controls".into());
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
        page(
            &mut frame, &raw[v], &raw[t], control, rigid, &mut stats, project,
        )?;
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
