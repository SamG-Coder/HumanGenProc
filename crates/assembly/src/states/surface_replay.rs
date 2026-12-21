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

fn unit(v: Point) -> Point {
    let scale = 1.0 / dot(v, v).max(1e-30).sqrt();
    v.map(|x| x * scale)
}

// Use ordinary f32 operations and square roots to avoid differences between
// native and WASM transcendental functions. Fit acos(x)/sqrt(1-x) on [0,1]
// with a cubic least-squares polynomial, then reflect obtuse angles.
fn angle(cosine: f32) -> f32 {
    let x = cosine.abs().min(1.0);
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
    for &face in &mesh.triangles {
        let mut ids = face;
        ids.sort_unstable();
        let [low, mid, high] = ids;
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
    source: &mut [Point],
    corners: &mut [Corner],
    depth: f32,
    rows: &mut [Row],
    encode: bool,
) -> Result<(), String> {
    corners.fill(Corner {
        normal: [0.; 3],
        depth_squared: depth * depth,
    });
    for &face in triangles {
        let ids = face.map(|i| i as usize);
        if ids.iter().any(|&i| i >= source.len()) {
            return Err("Invalid adipose shell topology".into());
        }
        let [a, b, c] = ids.map(|i| source[i]);
        let edges = [sub(b, a), sub(c, b), sub(a, c)];
        let [u, v, _] = edges;
        let n = unit([
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ]);
        let length2 = edges.map(|e| dot(e, e));
        let inv = length2.map(|l| 1.0 / l.max(1e-30).sqrt());
        for i in 0..3 {
            let prev = (i + 2) % 3;
            let weight = angle(-dot(edges[i], edges[prev]) * inv[i] * inv[prev]);
            let corner = &mut corners[ids[i]];
            if CLAMP {
                corner.depth_squared = corner.depth_squared.min(length2[i]).min(length2[prev]);
            }
            for (sum, x) in corner.normal.iter_mut().zip(n) {
                *sum += weight * x;
            }
        }
    }
    for ((point, corner), row) in source.iter_mut().zip(corners).zip(rows) {
        let distance = if !CLAMP {
            depth
        } else {
            corner.depth_squared.sqrt()
        };
        let prediction = sub(*point, unit(corner.normal).map(|x| x * distance));
        *point = correct(row, prediction, encode);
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
    let mut corners = vec![Corner::default(); SHELL];
    offset::<false>(faces, points, &mut corners, OFFSET, outer, encode)?;
    let thickness = (3.0 + 0.36 * f32::from(percent - 12)) / 1000.0;
    offset::<true>(faces, points, &mut corners, thickness, inner, encode)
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
    let (outer, rest) = rows.split_at_mut(SHELL);
    let (inner, rest) = rest.split_at_mut(SHELL);
    let (left_rows, rest) = rest.split_at_mut(left.vertices.len());
    let (right_rows, skin_rows) = rest.split_at_mut(right.vertices.len());
    surface(left, left_rows, encode)?;
    surface(right, right_rows, encode)?;
    if !encode {
        surface(skin, skin_rows, false)?;
    }
    // The original point mask removes lid supports while preserving order.
    // Match retained skin vertices in one forward scan of the rest shape.
    // 0.5 micrometres covers the observed float conversion of the 1.4 mm offset.
    let mut retained = skin.vertices.iter().zip(skin_rows.iter());
    let mut points = Vec::with_capacity(SHELL);
    for &vertex in &fat.vertices[..SHELL] {
        let (_, row) = retained
            .find(|&(&base, _)| {
                let delta = sub(base, vertex);
                (dot(delta, delta).sqrt() - OFFSET).abs() <= 0.000_000_5
            })
            .ok_or("Missing skin to adipose correspondence")?;
        points.push(triplet(*row).map(f32::from_bits));
    }
    let faces = fat.triangles.get(..OUTER_FACES).ok_or(fail)?;
    shells(faces, &mut points, outer, inner, percent, encode)?;
    if encode {
        surface(skin, skin_rows, true)?;
    }
    Ok(())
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
        let mut points = [[0.; 3], [0.001, 0., 0.], [0., 0.005, 0.]];
        let mut corners = [Corner::default(); 3];
        let faces = [[0, 1, 2]];
        offset::<false>(
            &faces,
            &mut points,
            &mut corners,
            OFFSET,
            &mut [[0; 12]; 3],
            false,
        )
        .unwrap();
        for point in points {
            assert!((point[2] + OFFSET).abs() < 1e-9);
        }
        offset::<true>(
            &faces,
            &mut points,
            &mut corners,
            0.004,
            &mut [[0; 12]; 3],
            false,
        )
        .unwrap();
        for (point, expected) in points.iter().zip([0.001, 0.001, 0.004]) {
            assert!((point[2] + OFFSET + expected).abs() < 1e-9);
        }
        assert!(
            offset::<true>(
                &[[0, 1, 3]],
                &mut points,
                &mut corners,
                0.004,
                &mut [[0; 12]; 3],
                false
            )
            .is_err()
        );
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
