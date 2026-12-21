//! Rebuild T02 from the already reconstructed T09, including the original
//! per-vertex thickness clamp. Both passes are predictors only. The signed
//! corrections are differences of IEEE words, so no prediction can round
//! away the measured result. Inputs are canonical metres in capture order.
use crate::{Assembly, Mesh, triplet};
use std::f32::consts::PI;

type Point = [f32; 3];
type Row = [u8; 12];
pub(crate) const SHELL: usize = 133_099;
pub(crate) const OUTER_FACES: usize = 265_461;
pub(crate) const OFFSET: f32 = 0.0014;

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

// Ordered comparisons give the finite bound for NaNs, like f32::min/max.
// These lower to selects in WebAssembly even when a clipped edge is invalid.
fn cap(value: f32, bound: f32) -> f32 {
    if value < bound { value } else { bound }
}

fn inv_length(len2: f32) -> f32 {
    let bounded = if len2 > 1e-30 { len2 } else { 1e-30 };
    1.0 / bounded.sqrt()
}

fn unit(v: Point) -> Point {
    let scale = inv_length(dot(v, v));
    v.map(|x| x * scale)
}

// Use ordinary f32 operations and square roots to avoid differences between
// native and WASM transcendental functions. Fit acos(x)/sqrt(1-x) on [0,1]
// with a cubic least-squares polynomial, then reflect obtuse angles.
fn angle(cosine: f32) -> f32 {
    let x = cap(cosine.abs(), 1.0);
    let p = 1.570_656_4 + x * (-0.211_565_96 + x * (0.073_327_97 - 0.018_310_62 * x));
    let acute = (1.0 - x).sqrt() * p;
    if cosine < 0.0 { PI - acute } else { acute }
}

// Return the actual point on both paths. Downstream predictions must use
// corrected positions exactly as they were produced by the source modifier.
fn correct(row: &mut Row, prediction: Point, encode: bool) -> Point {
    let words = triplet(*row);
    let mut point = [0.; 3];
    for (axis, bytes) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let predicted = prediction[axis].to_bits();
        let value = if encode {
            words[axis].wrapping_sub(predicted)
        } else {
            words[axis].wrapping_add(predicted)
        };
        *bytes = value.to_le_bytes();
        point[axis] = f32::from_bits(if encode { words[axis] } else { value });
    }
    point
}

// Skin and both linings share topology across compositions. Reuse a prior
// neighbour's displacement. Encoding walks backwards to keep parents intact.
fn surface(mesh: &Mesh, rows: &mut [Row], encode: bool) -> Result<(), String> {
    let mut parent = vec![0u32; rows.len()];
    for &[a, b, c] in &mesh.triangles {
        // Sort just three indices with a fixed number of comparisons.
        let (lo, hi) = (a.min(b), a.max(b));
        let low = lo.min(c);
        let mid = lo.max(c.min(hi));
        let high = hi.max(c);
        if high as usize >= rows.len() || low == mid || mid == high {
            return Err("Invalid composition surface triangle".into());
        }
        parent[high as usize] = mid;
        parent[mid as usize] = low;
    }
    for j in 0..rows.len() {
        let i = if encode { rows.len() - 1 - j } else { j };
        let p = parent[i] as usize;
        let mut predicted = mesh.vertices[i];
        if p != i {
            let moved = sub(triplet(rows[p]).map(f32::from_bits), mesh.vertices[p]);
            for k in 0..3 {
                predicted[k] += moved[k];
            }
        }
        correct(&mut rows[i], predicted, encode);
    }
    Ok(())
}

#[derive(Clone, Copy, Default)]
struct Corner {
    normal: Point,
    depth_squared: f32,
}

// Accumulate angle-weighted normals and the shortest incident edge in one
// pass over the outer faces. The shell rim is generated later in Blender.
fn offset<const CLAMP: bool>(
    triangles: &[[u32; 3]],
    source: impl Fn(usize) -> Point,
    corners: &mut [Corner],
    depth: f32,
    rows: &mut [Row],
    encode: bool,
) -> Result<(), String> {
    corners.fill(Corner {
        normal: [0.; 3],
        depth_squared: depth * depth,
    });
    for &[a, b, c] in triangles {
        let (a, b, c) = (a as usize, b as usize, c as usize);
        if a >= corners.len() || b >= corners.len() || c >= corners.len() {
            return Err("Invalid adipose shell topology".into());
        }
        let (pa, pb, pc) = (source(a), source(b), source(c));
        let u = sub(pb, pa);
        let v = sub(pc, pb);
        let w = sub(pa, pc);
        let n = unit([
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ]);
        let [uu, vv, ww] = [dot(u, u), dot(v, v), dot(w, w)];
        let [iu, iv, iw] = [uu, vv, ww].map(inv_length);
        // Preserve winding and the multiplication order of the two
        // reciprocal lengths. Rounding here changes the correction words.
        let mut add = |id: usize, cosine: f32, left: f32, right: f32| {
            let weight = angle(cosine);
            let corner = &mut corners[id];
            if CLAMP {
                corner.depth_squared = cap(right, cap(left, corner.depth_squared));
            }
            for (sum, x) in corner.normal.iter_mut().zip(n) {
                *sum += weight * x;
            }
        };
        add(a, -dot(u, w) * iu * iw, uu, ww);
        add(b, -dot(v, u) * iv * iu, vv, uu);
        add(c, -dot(w, v) * iw * iv, ww, vv);
    }
    for (i, (corner, row)) in corners.iter().zip(rows).enumerate() {
        let distance = if !CLAMP {
            depth
        } else {
            corner.depth_squared.sqrt()
        };
        let prediction = sub(source(i), unit(corner.normal).map(|x| x * distance));
        correct(row, prediction, encode);
    }
    Ok(())
}

/// Reproduce the original 12% shell and the twenty higher composition
/// settings with the same vertex order, normal weighting and depth clamp.
pub(crate) fn shells(
    faces: &[[u32; 3]],
    points: &mut [Point],
    outer: &mut [Row],
    inner: &mut [Row],
    percent: u8,
    encode: bool,
) -> Result<(), String> {
    if !(12..=32).contains(&percent)
        || faces.len() != OUTER_FACES
        || [points.len(), outer.len(), inner.len()] != [SHELL; 3]
    {
        return Err("Incorrect dimensions for adipose shells".into());
    }
    replay(faces, |i| points[i], outer, inner, percent, encode)
}

fn replay(
    faces: &[[u32; 3]],
    source: impl Fn(usize) -> Point,
    outer: &mut [Row],
    inner: &mut [Row],
    percent: u8,
    encode: bool,
) -> Result<(), String> {
    let mut corners = vec![Corner::default(); outer.len()];
    let thickness = (3.0 + 0.36 * f32::from(percent - 12)) / 1000.0;
    // The inner shell depends on the actual outer positions. Read the
    // outer rows before encoding or after decoding, avoiding a copy.
    let interior = |outer: &[Row], corners: &mut [Corner], inner: &mut [Row]| {
        offset::<true>(
            faces,
            |i| triplet(outer[i]).map(f32::from_bits),
            corners,
            thickness,
            inner,
            encode,
        )
    };
    if encode {
        interior(outer, &mut corners, inner)?;
    }
    offset::<false>(faces, source, &mut corners, OFFSET, outer, encode)?;
    if !encode {
        interior(outer, &mut corners, inner)?;
    }
    Ok(())
}

/// Only the eyelid linings and skin are needed for the exterior and groom.
/// Their predictors read no shell coordinates or topology.
pub(super) fn exterior(body: &Assembly, recipe: &mut [u8]) -> Result<(), String> {
    if body.state_key().is_some() || recipe.len() != super::EXTERIOR_RECIPE_BYTES {
        return Err("Invalid exterior recipe".into());
    }
    let mut rows = recipe.as_chunks_mut::<12>().0;
    for (&id, count) in super::PRESET_IDS[1..].iter().zip([3276, 3276, 134_709]) {
        let mesh = body
            .meshes
            .get(id)
            .filter(|m| m.vertices.len() == count)
            .ok_or("Missing rest exterior surface")?;
        let (points, remaining) = rows.split_at_mut(count);
        surface(mesh, points, false)?;
        rows = remaining;
    }
    Ok(())
}

/// Reconstruct the shell from the already verified exterior positions.
pub(super) fn adipose(
    body: &Assembly,
    recipe: &mut [u8],
    posed_skin: &[Point],
    percent: u8,
) -> Result<(), String> {
    if body.state_key().is_some()
        || recipe.len() != super::ADIPOSE_RECIPE_BYTES
        || posed_skin.len() != 134_709
        || !(13..=32).contains(&percent)
    {
        return Err("Invalid adipose recipe".into());
    }
    let fat = body
        .meshes
        .get(super::PRESET_IDS[0])
        .ok_or("Missing T02 shell")?;
    let skin = body
        .meshes
        .get(super::PRESET_IDS[3])
        .ok_or("Missing T09 skin")?;
    if fat.vertices.len() != 2 * SHELL || skin.vertices.len() != posed_skin.len() {
        return Err("Missing rest contact surfaces".into());
    }
    project(
        fat,
        skin,
        recipe.as_chunks_mut::<12>().0,
        |i| posed_skin[i],
        percent,
        false,
    )
}

pub(super) fn transform(
    body: &Assembly,
    surfaces: &mut [u8],
    encode: bool,
    percent: u8,
) -> Result<(), String> {
    let fail = "Expected the original rest composition and four complete surfaces";
    let [fat, left, right, skin] = super::PRESET_IDS else {
        return Err(fail.into());
    };
    let get = |i: &usize| body.meshes.get(*i).ok_or(fail);
    let (fat, left, right, skin) = (get(fat)?, get(left)?, get(right)?, get(skin)?);
    let (rows, tail) = surfaces.as_chunks_mut::<12>();
    if body.state_key().is_some()
        || !(13..=32).contains(&percent)
        || fat.vertices.len() != 2 * SHELL
        || left.vertices.len() != 3276
        || right.vertices.len() != 3276
        || skin.vertices.len() != 134_709
        || rows.len() != 2 * SHELL + 2 * 3276 + 134_709
        || !tail.is_empty()
    {
        return Err(fail.into());
    }
    let (fat_rows, rest) = rows.split_at_mut(2 * SHELL);
    let (left_rows, rest) = rest.split_at_mut(left.vertices.len());
    let (right_rows, skin_rows) = rest.split_at_mut(right.vertices.len());
    surface(left, left_rows, encode)?;
    surface(right, right_rows, encode)?;
    if !encode {
        surface(skin, skin_rows, false)?;
    }
    project(
        fat,
        skin,
        fat_rows,
        |i| triplet(skin_rows[i]).map(f32::from_bits),
        percent,
        encode,
    )?;
    if encode {
        surface(skin, skin_rows, true)?;
    }
    Ok(())
}

fn project(
    fat: &Mesh,
    skin: &Mesh,
    rows: &mut [Row],
    posed_skin: impl Fn(usize) -> Point,
    percent: u8,
    encode: bool,
) -> Result<(), String> {
    let (outer, inner) = rows.split_at_mut(SHELL);
    // The original point mask removes lid supports while preserving order.
    // Match retained skin vertices in one forward scan of the rest shape.
    // 0.5 micrometres covers the observed float conversion of the 1.4 mm offset.
    let mut retained = skin.vertices.iter().enumerate();
    // Only the number of skipped vertices is needed per retained point.
    // A complete correspondence can skip at most 1,610 lid supports.
    let mut skipped = Vec::with_capacity(SHELL);
    for &vertex in &fat.vertices[..SHELL] {
        let (id, _) = retained
            .find(|&(_, &base)| {
                let delta = sub(base, vertex);
                (dot(delta, delta).sqrt() - OFFSET).abs() <= 0.000_000_5
            })
            .ok_or("Missing skin to adipose correspondence")?;
        skipped
            .push(u16::try_from(id - skipped.len()).map_err(|_| "Invalid skin exclusion count")?);
    }
    let faces = fat
        .triangles
        .get(..OUTER_FACES)
        .ok_or("Missing rest shell topology")?;
    replay(
        faces,
        |i| posed_skin(i + usize::from(skipped[i])),
        outer,
        inner,
        percent,
        encode,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(point: Point) -> Row {
        std::array::from_fn(|i| point[i / 4].to_le_bytes()[i % 4])
    }

    #[test]
    fn corrections_restore_signed_zero_and_nonlocal_displacements() {
        let original = bytes([-0.0, -0.045, 1.637]);
        let predicted = [0.0, 0.008, 1.637];
        let mut coded = original;
        assert_eq!(bytes(correct(&mut coded, predicted, true)), original);
        assert_eq!(triplet(coded)[2], 0);
        assert_ne!(coded, original);
        assert_eq!(bytes(correct(&mut coded, predicted, false)), original);
        assert_eq!(coded, original);
    }

    #[test]
    fn only_inner_depth_is_clamped_to_incident_edges() {
        let points = [[0.; 3], [0.001, 0., 0.], [0., 0.005, 0.]];
        let mut corners = [Corner::default(); 3];
        let faces = [[0, 1, 2]];
        let mut outer = [[0; 12]; 3];
        let mut inner = [[0; 12]; 3];
        offset::<false>(
            &faces,
            |i| points[i],
            &mut corners,
            OFFSET,
            &mut outer,
            false,
        )
        .unwrap();
        let read = |i: usize| triplet(outer[i]).map(f32::from_bits);
        for i in 0..3 {
            assert!((read(i)[2] + OFFSET).abs() < 1e-9);
        }
        offset::<true>(&faces, read, &mut corners, 0.004, &mut inner, false).unwrap();
        for (row, expected) in inner.iter().zip([0.001, 0.001, 0.004]) {
            let point = triplet(*row).map(f32::from_bits);
            assert!((point[2] + OFFSET + expected).abs() < 1e-9);
        }
        assert!(
            offset::<true>(&[[0, 1, 3]], read, &mut corners, 0.004, &mut inner, false).is_err()
        );
    }

    #[test]
    fn inner_prediction_reads_corrected_outer_rows_in_both_directions() {
        let points = [[0.; 3], [0.01, 0., 0.], [0., 0.01, 0.]];
        let faces = [[0, 1, 2]];
        let original = points.map(|[x, y, _]| bytes([x, y, -0.002]));
        let mut outer = original;
        let mut inner = points.map(|[x, y, _]| bytes([x, y, -0.002 - 0.003]));
        let original_inner = inner;
        replay(&faces, |i| points[i], &mut outer, &mut inner, 12, true).unwrap();
        assert_ne!(outer, [[0; 12]; 3]);
        assert_eq!(inner, [[0; 12]; 3]);
        replay(&faces, |i| points[i], &mut outer, &mut inner, 12, false).unwrap();
        assert_eq!(outer, original);
        assert_eq!(inner, original_inner);
    }

    #[test]
    fn surface_predictions_only_depend_on_prior_vertices() {
        let mesh = Mesh {
            vertices: vec![[0.; 3], [0.025, 0., 0.], [0., 0.25, 0.]],
            triangles: vec![[2, 0, 1]],
            name: String::new(),
            layer: String::new(),
            normals: vec![],
            original_vertices: 3,
            original_triangles: 1,
            original_slots: 0,
            materials: vec![],
            polygon_indices: vec![],
            material_slots: vec![],
        };
        let initial = [
            bytes([0., 0., 0.2]),
            bytes([0.025, 0., 0.2]),
            bytes([0., 0.25, 0.19]),
        ];
        let mut rows = initial;
        surface(&mesh, &mut rows, true).unwrap();
        assert_eq!(rows[1], [0; 12]);
        surface(&mesh, &mut rows, false).unwrap();
        assert_eq!(rows, initial);
    }
}
