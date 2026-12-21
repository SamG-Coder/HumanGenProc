//! Lossless transport for little-endian human capture streams. Only the native
//! baker needs the layout. Decoding in the browser requires the expected length
//! from the manifest. Capture blocks use one 1.5 MiB transform buffer.
//! Geometry programs also need page-local topology and position scratch.
//!
//! A frame has an eight-byte magic/version, a u32 decoded length, sequential
//! blocks or surface programs and an XXH64 checksum over all preceding bytes.
//! A capture payload exactly the decoded length is a literal copy.
//! The checksum detects accidental corruption. The caller still verifies the
//! decoded SHA-256 against a trusted manifest before using any geometry.
#![forbid(unsafe_code)]

use twox_hash::XxHash64;
mod bones;
mod entropy;
mod materials;
mod normals;
mod patches;
mod subdivision;
mod surfaces;
#[cfg(not(target_arch = "wasm32"))]
pub use surfaces::{ControlPoints, PageStats, encode_pages, encode_registered_pages};

#[cfg(not(target_arch = "wasm32"))]
mod encoder;
#[cfg(not(target_arch = "wasm32"))]
pub use encoder::encode;

const MAGIC: &[u8; 8] = b"HGPCAP01";
const MAX_BLOCK: usize = 65536 * 24;
const MAX_BLOCKS: usize = 16384;
/// Largest supported uncompressed file. A frame is at most 20 bytes larger.
pub const MAX_SIZE: usize = 128 << 20;
pub const OVERHEAD: usize = 20;

/// Layout in the uncompressed file. All words are little-endian.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// 24 bytes, xyz f32 followed by packed normal, colour and material words.
    Vertex,
    /// Page-local triangle indices, two bytes each.
    Index16,
    /// Three f32 coordinates, twelve bytes per point.
    Position,
    /// Four-byte indices, polygon IDs or other scalar words.
    Index32,
    /// Three independent signed corrections to predicted XYZ bit patterns.
    Correction,
}

/// A byte range of complete records. The start may be unaligned.
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub offset: usize,
    pub len: usize,
    pub kind: Kind,
}

// Each block starts with a u8 transform and u32 decoded byte count. The
// transform determines the number of equally sized, independently coded
// byte planes. A generic gap uses a single plane.
const BYTES: u8 = 0;
const VERTEX: u8 = 1;
const HIGH_WATER: u8 = 2;
const POSITION: u8 = 3;
const WORD: u8 = 4;
const CURVE: u8 = 5;
const QUADS: u8 = 6;
const CORRECTION: u8 = 7;

fn stride(transform: u8) -> Result<usize, String> {
    match transform {
        BYTES => Ok(1),
        HIGH_WATER | QUADS => Ok(2),
        WORD => Ok(4),
        POSITION | CURVE | CORRECTION => Ok(12),
        VERTEX => Ok(24),
        _ => Err("Unknown capture transform".into()),
    }
}

fn take<'a>(input: &mut &'a [u8], size: usize) -> Result<&'a [u8], String> {
    let (bytes, rest) = input.split_at_checked(size).ok_or("Truncated capture")?;
    *input = rest;
    Ok(bytes)
}

fn read_u32(input: &mut &[u8]) -> Result<u32, String> {
    Ok(u32::from_le_bytes(take(input, 4)?.try_into().unwrap()))
}

// Plane header: u32 coded size, zero for one repeated byte, decoded size
// for literals, otherwise a bounded LZ4 block. The top bit selects rANS.
fn plane(input: &mut &[u8], output: &mut [u8]) -> Result<(), String> {
    let header = read_u32(input)?;
    let n = (header & !entropy::FLAG) as usize;
    if n > output.len() {
        return Err("Oversized capture plane".into());
    }
    if header & entropy::FLAG != 0 {
        return entropy::unpack(take(input, n)?, output);
    }
    if n == 0 {
        output.fill(take(input, 1)?[0]);
    } else if n == output.len() {
        output.copy_from_slice(take(input, n)?);
    } else {
        let wrote = lz4_flex::block::decompress_into(take(input, n)?, output)
            .map_err(|_| "Invalid capture LZ4 block")?;
        if wrote != output.len() {
            return Err("Incomplete capture plane".into());
        }
    }
    Ok(())
}

fn unpack_indices(input: &[u8], output: &mut [u8]) {
    let (lo, hi) = input.split_at(input.len() / 2);
    let mut next = 0u16;
    for ((&l, &h), out) in lo.iter().zip(hi).zip(output.as_chunks_mut::<2>().0) {
        let code = u16::from_le_bytes([l, h]);
        *out = next.wrapping_sub(code).to_le_bytes();
        next = next.wrapping_add(u16::from(code == 0));
    }
}

fn unpack_quads(input: &[u8], output: &mut [u8]) {
    let (lo, hi) = input.split_at(input.len() / 2);
    let (quads, tail) = output.as_chunks_mut::<12>();
    let start = quads.len() * 4;
    let mut next = 0u16;
    let code = |i| u16::from_le_bytes([lo[i], hi[i]]);
    let mut vertex = |i| {
        let diff = code(i);
        let id = next.wrapping_sub(diff);
        next = next.max(id.saturating_add(1));
        id
    };
    for (i, out) in quads.iter_mut().enumerate() {
        let a = vertex(i * 4);
        let b = vertex(i * 4 + 1);
        let c = vertex(i * 4 + 2);
        let d = vertex(i * 4 + 3);
        let a2 = a.wrapping_add(code(start + 2 * i));
        let c2 = c.wrapping_add(code(start + 2 * i + 1));
        for (dest, id) in out
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip([a, b, c, a2, c2, d])
        {
            *dest = id.to_le_bytes();
        }
    }
    for (i, out) in tail.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        *out = code(quads.len() * 6 + i).to_le_bytes();
    }
}

// Integrate signed differences in the ring of u32 bit patterns. No float
// operations are performed, even for signed zero, infinities or NaN payloads.
fn unpack_words<const N: usize, const ORDER: u8>(input: &[u8], output: &mut [u8]) {
    let count = output.len() / N;
    for (lane, src) in input.chunks_exact(count * 4).enumerate() {
        let (lo, upper) = src.split_at(count);
        let (mid, upper) = upper.split_at(count);
        let (hi, top) = upper.split_at(count);
        let offset = lane * 4;
        let mut prev = 0u32;
        let mut delta = 0u32;
        for (i, out) in output.as_chunks_mut::<N>().0.iter_mut().enumerate() {
            let code = u32::from_le_bytes([lo[i], mid[i], hi[i], top[i]]);
            let diff = (code >> 1) ^ 0u32.wrapping_sub(code & 1);
            delta = if ORDER == 2 {
                delta.wrapping_add(diff)
            } else {
                diff
            };
            prev = if ORDER == 0 {
                delta
            } else {
                prev.wrapping_add(delta)
            };
            out[offset..offset + 4].copy_from_slice(&prev.to_le_bytes());
        }
    }
}

fn unpack_vertex<const ORDER: u8, const NORMALS: bool>(
    input: &[u8],
    output: &mut [u8],
    direct_material: bool,
) {
    let (positions, attributes) = input.split_at(input.len() / 2);
    unpack_words::<24, ORDER>(positions, output);
    let count = output.len() / 24;
    for (lane, src) in attributes.chunks_exact(count).enumerate() {
        let mut prev = 0u8;
        for (&b, out) in src.iter().zip(output.as_chunks_mut::<24>().0) {
            prev = if (NORMALS && lane < 3) || (direct_material && lane >= 4) {
                b
            } else {
                prev.wrapping_add(b)
            };
            out[12 + lane] = prev;
        }
    }
    if direct_material {
        return;
    }
    for row in output.as_chunks_mut::<24>().0 {
        row[16] = row[16].wrapping_add(row[17]);
        row[18] = row[18].wrapping_add(row[17]);
    }
}

/// Decode a single frame. The caller supplies an independently trusted
/// uncompressed length, never a size copied from the incoming frame.
pub fn decode(input: &[u8], expected_size: usize) -> Result<Vec<u8>, String> {
    decode_with(input, expected_size, None)
}

/// Position predictor derived from the authenticated surface manifest.
pub type Projection<'a> = &'a dyn Fn([f32; 3]) -> [f32; 3];

/// Project coarse subdivision positions before applying exact corrections.
/// The stream checksum covers only the encoded bytes. As with all other
/// programs, the caller verifies the final page against the manifest.
pub fn decode_with(
    input: &[u8],
    expected_size: usize,
    project: Option<Projection<'_>>,
) -> Result<Vec<u8>, String> {
    if expected_size > MAX_SIZE || !(OVERHEAD..=expected_size + OVERHEAD).contains(&input.len()) {
        return Err("Invalid capture frame size".into());
    }
    let (body, checksum) = input.split_at(input.len() - 8);
    let mut source = body;
    let magic = take(&mut source, 8)?;
    let surface = magic == surfaces::MAGIC || magic == surfaces::LEGACY;
    if (magic != MAGIC && !surface) || read_u32(&mut source)? as usize != expected_size {
        return Err("Wrong capture version or size".into());
    }
    if XxHash64::oneshot(0, body).to_le_bytes() != checksum {
        return Err("Corrupt capture checksum".into());
    }
    if surface {
        return surfaces::decode(source, expected_size, magic == surfaces::LEGACY, project);
    }
    if source.len() == expected_size {
        return Ok(source.to_vec());
    }
    let mut output = vec![0; expected_size];
    let mut scratch = Vec::new();
    let mut rest = output.as_mut_slice();
    for _ in 0..MAX_BLOCKS {
        let transform = take(&mut source, 1)?[0];
        let width = stride(transform)?;
        let len = read_u32(&mut source)? as usize;
        if !(1..=MAX_BLOCK).contains(&len) || !len.is_multiple_of(width) {
            return Err("Invalid capture block size".into());
        }
        let (dest, tail) = rest
            .split_at_mut_checked(len)
            .ok_or("Excess capture output")?;
        rest = tail;
        if transform == BYTES {
            plane(&mut source, dest)?;
        } else {
            if scratch.is_empty() {
                scratch.resize(MAX_BLOCK.min(expected_size), 0);
            }
            let data = &mut scratch[..len];
            for lane in data.chunks_exact_mut(len / width) {
                plane(&mut source, lane)?;
            }
            match transform {
                HIGH_WATER => unpack_indices(data, dest),
                QUADS => unpack_quads(data, dest),
                VERTEX => unpack_vertex::<1, false>(data, dest, false),
                WORD => unpack_words::<4, 1>(data, dest),
                POSITION => unpack_words::<12, 1>(data, dest),
                CURVE => unpack_words::<12, 2>(data, dest),
                CORRECTION => unpack_words::<12, 0>(data, dest),
                _ => unreachable!(),
            }
        }
        if rest.is_empty() {
            if !source.is_empty() {
                return Err("Trailing capture data".into());
            }
            return Ok(output);
        }
    }
    Err("Excess capture blocks".into())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
