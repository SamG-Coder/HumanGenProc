//! In-place reconstruction of the four rest meshes, in the original order.
//! T09 uses the shader's rest coordinates. Its topology and a point mask
//! define both T02 shells. The two T11 grids start at the T09 lid margins.
//! Every generated position retains a signed correction in its own XYZ slot.
//! The complete restored payload must still pass editable::load's digest.

use super::{INVENTORY, MAGIC, SIZE, SKIN_BYTES, TISSUE_BYTES, check_inventory};
use crate::states::surface_replay::{OFFSET, OUTER_FACES, SHELL, shells};
use crate::triplet;

type Row = [u8; 12];
type Point = [f32; 3];
const SKIN: usize = 134_709;
pub(super) const EXCLUDED: usize = SKIN - SHELL;
pub(super) const RIM: usize = 725;
pub(super) const LID: usize = 42;
const STEPS: usize = 6;
const RING: usize = LID * STEPS;
const ROWS: usize = 13;

#[derive(Clone, Copy)]
pub(super) enum Layer {
    Adipose,
    Lining,
    Skin,
}

struct Mesh<'a> {
    points: &'a mut [Row],
    faces: &'a mut [Row],
}

// A generated field must agree exactly at bake time. Its zero words cost
// one constant byte per plane and retain the stream layout for in-place use.
fn generated<const N: usize>(
    slot: &mut [u8; N],
    value: [u8; N],
    encode: bool,
) -> Result<(), String> {
    let (from, to) = if encode {
        (value, [0; N])
    } else {
        ([0; N], value)
    };
    if *slot != from {
        return Err("Rest mesh topology or material differs from the generator".into());
    }
    *slot = to;
    Ok(())
}

impl Layer {
    pub(super) const fn counts(self) -> (usize, usize, usize) {
        match self {
            Layer::Adipose => (
                2 * SHELL,
                2 * (OUTER_FACES + RIM),
                2 * (OUTER_FACES - 6) + RIM,
            ),
            Layer::Lining => (ROWS * RING, 2 * (ROWS - 1) * RING, (ROWS - 1) * RING),
            Layer::Skin => (SKIN, 268_845, 268_755),
        }
    }

    pub(super) const fn bytes(self) -> usize {
        let (nv, nt, np) = self.counts();
        nv * 12 + nt * 16 + np * 4
    }
}

fn read_mesh<'a>(data: &mut &'a mut [u8], layer: Layer, encode: bool) -> Result<Mesh<'a>, String> {
    let (nv, nt, np) = layer.counts();
    let raw = data
        .split_off_mut(..layer.bytes())
        .ok_or("Truncated editable topology")?;
    let (points, rest) = raw.split_at_mut(nv * 12);
    let (faces, rest) = rest.split_at_mut(nt * 12);
    let (polygons, slots) = rest.split_at_mut(nt * 4);
    let mut ids = polygons.as_chunks_mut::<4>().0.iter_mut();
    for (id, slot) in slots.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        // Box faces are quads. The T02 rim and the two T09 lid margins
        // also supply one quad per edge. Interior faces are triangles.
        let (quad, material): (_, u32) = match layer {
            Layer::Adipose => {
                let n = OUTER_FACES - 6;
                (id >= 2 * n || id % n < 6, 3)
            }
            Layer::Lining => (true, 0),
            Layer::Skin => (id < 6 || id >= np - 2 * LID, if id < 6 { 1 } else { 2 }),
        };
        generated(slot, material.to_le_bytes(), encode)?;
        for _ in 0..=usize::from(quad) {
            generated(
                ids.next().ok_or("Missing polygon ID")?,
                (id as u32).to_le_bytes(),
                encode,
            )?;
        }
    }
    if ids.len() != 0 {
        return Err("Unexpected polygon count".into());
    }
    Ok(Mesh {
        points: points.as_chunks_mut::<12>().0,
        faces: faces.as_chunks_mut::<12>().0,
    })
}

fn indices(ids: [u32; 3]) -> Row {
    let bytes = ids.map(u32::to_le_bytes);
    std::array::from_fn(|i| bytes[i / 4][i % 4])
}

fn point(row: &Row) -> Point {
    triplet(*row).map(f32::from_bits)
}

fn correct(row: &mut Row, prediction: Point, encode: bool) {
    let words = triplet(*row);
    *row = indices(std::array::from_fn(|i| {
        if encode {
            words[i].wrapping_sub(prediction[i].to_bits())
        } else {
            words[i].wrapping_add(prediction[i].to_bits())
        }
    }));
}

fn skin(points: &mut [Row], samples: &[u8], encode: bool) -> Result<(), String> {
    if points.len() != SKIN || samples.len() != 44 * SKIN {
        return Err("Unexpected rest grain field length".into());
    }
    // Original grain coordinates are Blender XYZ millimetres. The mesh
    // uses X, Z, -Y in metres. Lid changes and roundoff remain in the code.
    for (row, sample) in points.iter_mut().zip(samples.as_chunks::<44>().0) {
        let xyz = sample[12..24].try_into().unwrap();
        let [x, y, z] = point(xyz);
        correct(row, [x / 1000., z / 1000., -y / 1000.], encode);
    }
    Ok(())
}

fn lining(eye: Mesh<'_>, skin: &[Row], left: bool, encode: bool) -> Result<(), String> {
    // The first ring interpolates six samples per skin edge. The loops
    // begin at different anchors and run in opposite directions.
    let anchor = |j: usize| {
        let id = if left {
            SKIN - LID + (21 + j) % LID
        } else {
            SKIN - 2 * LID + (22 + LID - j) % LID
        };
        point(&skin[id])
    };
    // Traverse backwards at bake time to read the original previous rings.
    for n in 0..eye.points.len() {
        let i = if encode { eye.points.len() - 1 - n } else { n };
        let predicted = if i < RING {
            let a = anchor(i / STEPS);
            let b = anchor(i / STEPS + 1);
            let t = (i % STEPS) as f32 / STEPS as f32;
            std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
        } else if i < 2 * RING {
            point(&eye.points[i - RING])
        } else {
            let a = point(&eye.points[i - RING]);
            let b = point(&eye.points[i - 2 * RING]);
            std::array::from_fn(|k| a[k] + (a[k] - b[k]))
        };
        correct(&mut eye.points[i], predicted, encode);
    }
    for (i, pair) in eye.faces.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let j = if (i + 1).is_multiple_of(RING) {
            i + 1 - RING
        } else {
            i + 1
        };
        let [a, b, c, d] = if left {
            [i + RING, j + RING, j, i]
        } else {
            [i, j, j + RING, i + RING]
        }
        .map(|v| v as u32);
        generated(&mut pair[0], indices([a, b, c]), encode)?;
        generated(&mut pair[1], indices([a, c, d]), encode)?;
    }
    Ok(())
}

// The source point mask excludes lid supports. Infer it once at bake time
// using the same ordered 0.5 micrometre correspondence as composition replay.
// The mask occupies the start of the otherwise generated outer index stream.
fn infer(skin: &[Row], fat: &[Row]) -> Result<Vec<u32>, String> {
    let mut remap = vec![u32::MAX; SKIN];
    let mut cursor = 0;
    for (i, row) in skin.iter().enumerate() {
        let Some(target) = fat.get(cursor) else {
            break;
        };
        let a = point(row);
        let b = point(target);
        let [x, y, z] = std::array::from_fn(|j| a[j] - b[j]);
        if ((x * x + y * y + z * z).sqrt() - OFFSET).abs() <= 0.000_000_5 {
            remap[i] = cursor as u32;
            cursor += 1;
        }
    }
    if cursor != SHELL {
        return Err("Incomplete rest skin to fat correspondence".into());
    }
    Ok(remap)
}

// Return original skin IDs in the order used by both adipose shells.
fn kept(mask: &[u8]) -> Result<Vec<usize>, String> {
    if mask.len() != EXCLUDED * 4 {
        return Err("Incomplete rest skin exclusion mask".into());
    }
    let mut first = 0;
    let mut ids = Vec::with_capacity(SHELL);
    for &word in mask.as_chunks::<4>().0 {
        let i = u32::from_le_bytes(word) as usize;
        if i < first || i >= SKIN {
            return Err("Invalid rest skin exclusion mask".into());
        }
        ids.extend(first..i);
        first = i + 1;
    }
    ids.extend(first..SKIN);
    Ok(ids)
}

/// Same correspondence for native builds that start with mesh controls alone.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn retained_at_rest(body: &crate::Assembly) -> Result<Vec<usize>, String> {
    let [fat, skin] = [super::PRESET_IDS[0], super::PRESET_IDS[3]];
    let get = |id| {
        body.meshes
            .get(id)
            .map(|m: &crate::Mesh| m.vertices.as_slice())
            .ok_or("Missing control mesh")
    };
    let (fat, skin) = (get(fat)?, get(skin)?);
    if cfg!(target_endian = "big") || fat.len() != 2 * SHELL || skin.len() != SKIN {
        return Err("Invalid rest material controls".into());
    }
    let map = infer(
        bytemuck::cast_slice(skin),
        bytemuck::cast_slice(&fat[..SHELL]),
    )?;
    Ok(map
        .into_iter()
        .enumerate()
        .filter_map(|(i, id)| (id != u32::MAX).then_some(i))
        .collect())
}

/// For the material reconstruction while the topology is encoded.
pub(super) fn retained(bytes: &[u8]) -> Result<Vec<usize>, String> {
    const START: usize = MAGIC.len() + INVENTORY + 2 * SHELL * 12;
    if bytes.len() != SIZE || !bytes.starts_with(MAGIC) {
        return Err("Invalid editable mesh stream".into());
    }
    kept(&bytes[START..START + EXCLUDED * 4])
}

fn shell_triangles(
    faces: &[[u32; 3]],
    outside: &mut [Row],
    inside: &mut [Row],
    encode: bool,
) -> Result<(), String> {
    for (i, &[a, b, c]) in faces.iter().enumerate() {
        generated(&mut outside[i], indices([a, b, c]), encode)?;
        // Reverse polygon winding before triangulating the inner shell.
        // The six initial quad faces keep their original diagonal.
        let reversed = if i >= 12 {
            [a, c, b]
        } else if i % 2 == 0 {
            [a, faces[i + 1][2], c]
        } else {
            [a, b, faces[i - 1][1]]
        };
        generated(
            &mut inside[i],
            indices(reversed.map(|id| id + SHELL as u32)),
            encode,
        )?;
    }
    Ok(())
}

fn close_rim(rim: &mut [Row], encode: bool) -> Result<(), String> {
    // Two ordered boundary endpoints generate both triangles of each rim quad.
    for pair in rim.as_chunks_mut::<2>().0 {
        let [a, b, _] = triplet(pair[0]);
        if a as usize >= SHELL || b as usize >= SHELL || a == b {
            return Err("Invalid adipose rim edge".into());
        }
        let c = b + SHELL as u32;
        let d = a + SHELL as u32;
        generated(
            &mut pair[0].as_chunks_mut::<4>().0[2],
            c.to_le_bytes(),
            encode,
        )?;
        generated(&mut pair[1], indices([a, c, d]), encode)?;
    }
    Ok(())
}

fn read_mask(fat: &mut Mesh<'_>) -> Result<(Vec<u32>, Vec<usize>), String> {
    let mask = &mut fat.faces.as_flattened_mut()[..EXCLUDED * 4];
    let retained = kept(mask)?;
    let mut remap = vec![u32::MAX; SKIN];
    for (index, &original) in retained.iter().enumerate() {
        remap[original] = index as u32;
    }
    mask.fill(0);
    Ok((remap, retained))
}

fn adipose(
    fat: Mesh<'_>,
    points: impl Iterator<Item = Point>,
    triangles: impl Iterator<Item = [u32; 3]>,
    remap: Vec<u32>,
    encode: bool,
) -> Result<(), String> {
    let (outer, inner) = fat.points.split_at_mut(SHELL);
    let (outside, rest) = fat.faces.split_at_mut(OUTER_FACES);
    let (inside, rim) = rest.split_at_mut(OUTER_FACES);
    let mut source = Vec::with_capacity(SHELL);
    for (p, &id) in points.zip(&remap) {
        if id != u32::MAX {
            source.push(p);
        }
    }
    let mut faces = Vec::with_capacity(OUTER_FACES);
    for t in triangles {
        let ids = t.map(|v| v as usize);
        if ids.iter().any(|&v| v >= SKIN) {
            return Err("Skin triangle outside vertex array".into());
        }
        let mapped = ids.map(|v| remap[v]);
        if !mapped.contains(&u32::MAX) {
            faces.push(mapped);
        }
    }
    if faces.len() != OUTER_FACES {
        return Err("Incorrect rest adipose topology".into());
    }
    shell_triangles(&faces, outside, inside, encode)?;
    if encode {
        let dropped = remap.iter().enumerate().filter(|&(_, id)| *id == u32::MAX);
        for (word, (id, _)) in outside
            .as_flattened_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(dropped)
        {
            *word = (id as u32).to_le_bytes();
        }
    }
    drop(remap);
    close_rim(rim, encode)?;
    shells(&faces, &mut source, outer, inner, 12, encode)
}

/// Only a T02 request needs the exclusion mask and the two shell passes.
/// Use the installed rest skin directly, including the corrected positions.
pub(super) fn restore_adipose(
    mut bytes: &mut [u8],
    skin: &crate::Mesh,
) -> Result<Vec<usize>, String> {
    if skin.vertices.len() != SKIN || skin.triangles.len() != Layer::Skin.counts().1 {
        return Err("Incomplete rest skin for adipose".into());
    }
    let mut fat = read_mesh(&mut bytes, Layer::Adipose, false)?;
    let (remap, retained) = read_mask(&mut fat)?;
    adipose(
        fat,
        skin.vertices.iter().copied(),
        skin.triangles.iter().copied(),
        remap,
        false,
    )?;
    Ok(retained)
}

/// Transform only the four mesh fields. Encode before transforming shader
/// samples, decode after restoring them. Discard the buffer on any error.
pub(super) fn transform(bytes: &mut [u8], encode: bool) -> Result<(), String> {
    if bytes.len() != SIZE || !bytes.starts_with(MAGIC) {
        return Err("Invalid editable mesh stream".into());
    }
    let start = MAGIC.len() + INVENTORY;
    check_inventory(&bytes[MAGIC.len()..start])?;
    let (raw, attributes) = bytes.split_at_mut(SIZE - SKIN_BYTES - TISSUE_BYTES);
    let samples = &attributes[..SKIN_BYTES];
    let mut fields = &mut raw[start..];
    let fat = read_mesh(&mut fields, Layer::Adipose, encode)?;
    surfaces(fields, samples, Some(fat), encode)
}

/// Recreate only T11/T09, without allocating shell positions or topology.
pub(super) fn restore_exterior(fields: &mut [u8], samples: &[u8]) -> Result<(), String> {
    surfaces(fields, samples, None, false)
}

fn surfaces(
    mut fields: &mut [u8],
    samples: &[u8],
    fat: Option<Mesh<'_>>,
    encode: bool,
) -> Result<(), String> {
    let left = read_mesh(&mut fields, Layer::Lining, encode)?;
    let right = read_mesh(&mut fields, Layer::Lining, encode)?;
    let surface = read_mesh(&mut fields, Layer::Skin, encode)?;
    if !encode {
        skin(surface.points, samples, false)?;
    }
    if let Some(mut fat) = fat {
        let remap = if encode {
            infer(surface.points, &fat.points[..SHELL])?
        } else {
            read_mask(&mut fat)?.0
        };
        adipose(
            fat,
            surface.points.iter().map(point),
            surface.faces.iter().copied().map(triplet),
            remap,
            encode,
        )?;
    }
    lining(left, surface.points, true, encode)?;
    lining(right, surface.points, false, encode)?;
    if encode {
        skin(surface.points, samples, true)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xyz(point: Point) -> Row {
        indices(point.map(f32::to_bits))
    }

    #[test]
    fn skin_reorders_grain_axes_and_preserves_corrections() {
        let mut rows = vec![[0; 12]; SKIN];
        let mut samples = vec![0; SKIN_BYTES];
        samples[12..24].copy_from_slice(&xyz([250., -500., 125.]));
        let original = xyz([0.25_f32.next_up(), 0.125, 0.5]);
        rows[0] = original;
        rows[1] = xyz([-0., 0., 0.]);
        assert!(skin(&mut rows, &samples[1..], true).is_err());
        skin(&mut rows, &samples, true).unwrap();
        assert_eq!(triplet(rows[0]), [1, 0, 0]);
        skin(&mut rows, &samples, false).unwrap();
        assert_eq!(rows[0], original);
        assert_eq!(rows[1], xyz([-0., 0., 0.]));
    }

    #[test]
    fn ordered_exclusions_restore_exact_source_ids() {
        let mut mask: Vec<_> = (1..=EXCLUDED as u32).flat_map(u32::to_le_bytes).collect();
        let ids = kept(&mask).unwrap();
        assert_eq!(ids.len(), SHELL);
        assert_eq!(&ids[..2], &[0, EXCLUDED + 1]);
        assert_eq!(ids.last(), Some(&(SKIN - 1)));
        assert!(kept(&mask[4..]).is_err());
        mask[4..8].copy_from_slice(&1u32.to_le_bytes());
        assert!(kept(&mask).is_err());
        mask[4..8].copy_from_slice(&(SKIN as u32).to_le_bytes());
        assert!(kept(&mask).is_err());
        assert!(retained(MAGIC).is_err());
        assert!(transform(&mut [], false).is_err());
    }

    #[test]
    fn shell_winding_keeps_quad_diagonals_and_closes_boundary_edges() {
        let mut faces = [[0, 2, 3]; 13];
        for pair in faces[..12].as_chunks_mut::<2>().0 {
            pair[1] = [0, 3, 1];
        }
        let mut outside = [[0; 12]; 13];
        let mut inside = [[0; 12]; 13];
        shell_triangles(&faces, &mut outside, &mut inside, false).unwrap();
        let n = SHELL as u32;
        assert_eq!(triplet(inside[0]), [n, n + 1, n + 3]);
        assert_eq!(triplet(inside[1]), [n, n + 3, n + 2]);
        assert_eq!(triplet(inside[12]), [n, n + 3, n + 2]);
        shell_triangles(&faces, &mut outside, &mut inside, true).unwrap();
        assert_eq!(inside, [[0; 12]; 13]);
        assert_eq!(outside, [[0; 12]; 13]);

        let mut rim = [indices([2, 3, 0]), [0; 12]];
        close_rim(&mut rim, false).unwrap();
        assert_eq!(triplet(rim[0]), [2, 3, n + 3]);
        assert_eq!(triplet(rim[1]), [2, n + 3, n + 2]);
        close_rim(&mut rim, true).unwrap();
        assert_eq!(rim, [indices([2, 3, 0]), [0; 12]]);
        rim[0] = indices([n, 3, 0]);
        assert!(close_rim(&mut rim, false).is_err());
    }

    #[test]
    fn quad_materials_and_triangle_ids_check_the_full_field() {
        let quads = (ROWS - 1) * RING;
        let mut raw = vec![0; ROWS * RING * 12 + quads * 36];
        let mut data = raw.as_mut_slice();
        read_mesh(&mut data, Layer::Lining, false).unwrap();
        assert!(data.is_empty());
        let end = raw.len() - 4 * quads;
        assert_eq!(
            raw[end - 8..end],
            ((quads - 1) as u32).to_le_bytes().repeat(2)
        );
        raw[end] = 1;
        assert!(read_mesh(&mut raw.as_mut_slice(), Layer::Lining, true).is_err());
        assert!(read_mesh(&mut &mut raw[1..], Layer::Lining, false).is_err());
    }

    #[test]
    fn lid_margins_wrap_with_opposite_winding_and_reject_mismatches() {
        let mut surface = vec![[0; 12]; SKIN];
        let mut points = vec![[0; 12]; ROWS * RING];
        let mut faces = vec![[0; 12]; 2 * (ROWS - 1) * RING];
        for (left, id, seam) in [
            (true, SKIN - LID + 21, [503, 252, 0]),
            (false, SKIN - 2 * LID + 22, [251, 0, 252]),
        ] {
            surface[id] = xyz([6., 0., 0.]);
            let eye = Mesh {
                points: &mut points,
                faces: &mut faces,
            };
            lining(eye, &surface, left, false).unwrap();
            assert_eq!(points[0], surface[id]);
            assert_eq!(points[1], xyz([5., 0., 0.]));
            assert_eq!(points[RING - 1], xyz([5., 0., 0.]));
            assert_eq!(points[points.len() - RING], surface[id]);
            assert_eq!(triplet(faces[2 * (RING - 1)]), seam);
            let eye = Mesh {
                points: &mut points,
                faces: &mut faces,
            };
            lining(eye, &surface, left, true).unwrap();
            assert!(points.iter().chain(&faces).all(|&x| x == [0; 12]));
        }
        faces[0] = indices([1, 2, 3]);
        let eye = Mesh {
            points: &mut points,
            faces: &mut faces,
        };
        assert!(lining(eye, &surface, true, false).is_err());
    }
}
