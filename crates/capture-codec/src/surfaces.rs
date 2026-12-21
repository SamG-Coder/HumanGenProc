//! Procedural, independently decodable GPU pages. Each page first describes
//! its topology, then any coarse control points, then exact corrections and
//! material data. Position recovery precedes normal generation.
use crate::{
    HIGH_WATER, MAX_BLOCK, MAX_BLOCKS, QUADS, bones, materials, normals, patches, plane, read_u32,
    subdivision, take, unpack_indices, unpack_quads, unpack_vertex, unpack_words,
};

pub(super) const LEGACY: &[u8; 8] = b"HGPMES01";
pub(super) const MAGIC: &[u8; 8] = b"HGPMES02";
// Upper bits augment the topology opcode. Bone predictions require
// source triangles, while tissue ramps can accompany either geometry.
const BONE: u8 = 0x80;
const MATERIAL: u8 = 0x40;
const COMPACT: u8 = 0x20;
// Interpolate tissue rest coordinates from the subdivision control cage.
const GRAIN: u8 = 0x10;

// Fully generated pages carry only colour coordinate, hue correction
// and profile. Four other channels are invariant across such pages.
fn implicit(lane: usize) -> Option<u8> {
    match lane {
        19 => Some(255),
        21..=23 => Some(0),
        _ => None,
    }
}
fn vertex_planes(src: &mut &[u8], scratch: &mut [u8], compact: bool) -> Result<(), String> {
    for (i, part) in scratch.chunks_exact_mut(scratch.len() / 24).enumerate() {
        if compact && let Some(value) = implicit(i) {
            part.fill(value);
        } else {
            plane(src, part)?;
        }
    }
    Ok(())
}
mod adjacency;
mod grain;
const SUBDIVIDE: u8 = 1;
const ADJOIN: u8 = 3;
// Same subdivision program, with a registered position predictor. Earlier
// decoders reject the new mode. Unaffected pages keep the original bytes.
const REGISTERED: u8 = 4;
type Point = [f32; 3];

fn corners(faces: &[patches::Face], count: usize) -> Vec<bool> {
    let mut used = vec![false; count];
    for face in faces {
        for &id in &face.corners {
            used[id as usize] = true;
        }
    }
    used
}

// Only allocate a rest-grain override on a page that actually moves.
// Preserving the unprojected predictor here avoids charging a second
// displacement in the shader residual as well as the coordinate residual.
fn project_positions(
    predicted: &mut [Point],
    project: crate::Projection<'_>,
) -> Result<Vec<Point>, String> {
    let n = predicted.len();
    let mut original = Vec::new();
    for (i, point) in predicted.iter_mut().enumerate() {
        if *point == [0.; 3] {
            continue;
        }
        let target = project(*point);
        if target != *point {
            if !target.iter().all(|v| v.is_finite()) || target == [0.; 3] {
                return Err("Invalid projected subdivision position".into());
            }
            if original.is_empty() {
                original.resize(n, [0.; 3]);
            }
            original[i] = *point;
            *point = target;
        }
    }
    Ok(original)
}

fn correct(vertices: &mut [u8], predicted: &[Point], encode: bool) {
    let mut previous = [0; 3];
    for (row, point) in vertices.as_chunks_mut::<24>().0.iter_mut().zip(predicted) {
        // Non-subdivided vertices on mixed pages have no cage prediction.
        // Reuse the preceding coordinate in that case, including at the origin.
        let prediction = if *point == [0.; 3] {
            previous
        } else {
            point.map(f32::to_bits)
        };
        for (axis, bytes) in row.as_chunks_mut::<4>().0.iter_mut().take(3).enumerate() {
            let bits = u32::from_le_bytes(*bytes);
            let result = if encode {
                bits.wrapping_sub(prediction[axis])
            } else {
                bits.wrapping_add(prediction[axis])
            };
            previous[axis] = if encode { bits } else { result };
            *bytes = result.to_le_bytes();
        }
    }
}

fn planes(src: &mut &[u8], scratch: &mut [u8], width: usize) -> Result<(), String> {
    for part in scratch.chunks_exact_mut(scratch.len() / width) {
        plane(src, part)?;
    }
    Ok(())
}

fn decode_controls(
    src: &mut &[u8],
    scratch: &mut [u8],
    faces: &[patches::Face],
    count: usize,
) -> Result<Vec<Point>, String> {
    let used = corners(faces, count);
    let len = used.iter().filter(|&&v| v).count() * 12;
    if len == 0 {
        return Err("Empty control cage".into());
    }
    let mut raw = vec![0; len];
    planes(src, &mut scratch[..len], 12)?;
    unpack_words::<12, 1>(&scratch[..len], &mut raw);
    let mut values = raw.as_chunks::<4>().0.iter();
    let mut control = vec![[0.; 3]; count];
    for (point, active) in control.iter_mut().zip(used) {
        if active {
            for x in point {
                *x = f32::from_le_bytes(*values.next().ok_or("Missing control point")?);
                if !x.is_finite() {
                    return Err("Invalid control point".into());
                }
            }
        }
    }
    Ok(control)
}

pub(super) fn decode(
    mut src: &[u8],
    size: usize,
    legacy: bool,
    project: Option<crate::Projection<'_>>,
) -> Result<Vec<u8>, String> {
    let mut bytes = vec![0; size];
    let mut output = bytes.as_mut_slice();
    let mut scratch = Vec::new();
    for _ in 0..MAX_BLOCKS {
        let count = read_u32(&mut src)? as usize;
        let ni = read_u32(&mut src)? as usize;
        if !(1..=65536).contains(&count) || !(6..=MAX_BLOCK).contains(&ni) || !ni.is_multiple_of(6)
        {
            return Err("Invalid generated page layout".into());
        }
        let nv = count * 24;
        let (page, rest) = output
            .split_at_mut_checked(nv + ni.next_multiple_of(4))
            .ok_or("Generated page exceeds stream")?;
        output = rest;
        let (vertices, tail) = page.split_at_mut(nv);
        let indices = &mut tail[..ni];
        if scratch.len() < nv.max(ni) {
            scratch.resize(nv.max(ni), 0);
        }
        let tag = take(&mut src, 1)?[0];
        let mode = tag & !(BONE | MATERIAL | COMPACT | GRAIN);
        let compact = tag & COMPACT != 0;
        let rigid = tag & BONE != 0;
        let material = tag & MATERIAL != 0;
        let has_grain = tag & GRAIN != 0;
        let subdivided = matches!(mode, SUBDIVIDE | REGISTERED);
        if (compact && !material)
            || (legacy && (mode != tag || matches!(mode, ADJOIN | REGISTERED)))
            || (rigid && subdivided)
            || (has_grain && (!subdivided || compact))
        {
            return Err("Invalid surface program flags".into());
        }
        match mode {
            SUBDIVIDE | REGISTERED => {
                let faces = patches::decode(&mut src, indices, count)?;
                let control = decode_controls(&mut src, &mut scratch, &faces, count)?;
                let mut predicted = subdivision::generate(&control, &faces, count)?;
                let original = if mode == REGISTERED {
                    project_positions(&mut predicted, project.ok_or("Missing registration field")?)?
                } else {
                    Vec::new()
                };
                vertex_planes(&mut src, &mut scratch[..nv], compact)?;
                unpack_vertex::<0, true>(&scratch[..nv], vertices, material);
                correct(vertices, &predicted, false);
                if has_grain {
                    if !grain::present(vertices) {
                        return Err("Grain program has no shader vertices".into());
                    }
                    grain::transform(vertices, &control, &faces, &mut scratch[..count], &original);
                }
            }
            HIGH_WATER | QUADS | ADJOIN => {
                if mode == ADJOIN {
                    adjacency::decode(&mut src, &mut scratch, indices)?;
                } else {
                    planes(&mut src, &mut scratch[..ni], 2)?;
                    if mode == QUADS {
                        unpack_quads(&scratch[..ni], indices);
                    } else {
                        unpack_indices(&scratch[..ni], indices);
                    }
                }
                vertex_planes(&mut src, &mut scratch[..nv], compact)?;
                if rigid {
                    unpack_vertex::<0, true>(&scratch[..nv], vertices, material);
                    bones::transform(vertices, indices, false)?;
                } else {
                    unpack_vertex::<1, true>(&scratch[..nv], vertices, material);
                }
            }
            _ => return Err("Invalid surface representation".into()),
        }
        if material {
            materials::transform(vertices, false)?;
        }
        normals::transform(vertices, indices, false)?;
        if output.is_empty() {
            if !src.is_empty() {
                return Err("Trailing surface data".into());
            }
            return Ok(bytes);
        }
    }
    Err("Too many procedural pages".into())
}

#[cfg(not(target_arch = "wasm32"))]
mod bake;
#[cfg(not(target_arch = "wasm32"))]
pub use bake::{ControlPoints, PageStats, encode_pages, encode_registered_pages};
