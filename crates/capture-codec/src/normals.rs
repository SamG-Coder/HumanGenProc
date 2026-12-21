//! Generate signed normal components from page geometry. Every corner kept
//! by the renderer contributes to a vertex sum. Page cuts, material seams,
//! source-space transforms and quantisation can change the result, so the
//! encoder always retains the exact component-wise correction.
//!
//! The predictor is part of the wire format. Keep the same f32 evaluation
//! order on native and WASM, without fused operations or platform trig.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

type Vector = [f32; 3];
type Vertex = [u8; 24];
type Triangle = [u8; 6];

fn position(v: &Vertex) -> Vector {
    let words = v.as_chunks::<4>().0;
    [words[0], words[1], words[2]].map(f32::from_le_bytes)
}

fn ids(t: &Triangle) -> [usize; 3] {
    let &[a, b, c, d, e, f] = t;
    [[a, b], [c, d], [e, f]].map(|pair| usize::from(u16::from_le_bytes(pair)))
}

fn sub(a: Vector, b: Vector) -> Vector {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: Vector) -> f32 {
    dot(a, a).sqrt()
}

fn unit(v: Vector) -> Vector {
    let inv = 1.0 / length(v);
    if inv.is_finite() {
        v.map(|x| x * inv)
    } else {
        [0.0; 3]
    }
}

fn accumulate(sum: &mut Vector, normal: Vector, weight: f32) {
    for i in 0..3 {
        sum[i] += weight * normal[i];
    }
}

// atan2(area, dot) via an odd least-squares fit of atan on [-1, 1].
// The angle subtraction keeps the argument bounded for narrow triangles.
fn triangle_angle(area: f32, dot: f32) -> f32 {
    let x = (area - dot.abs()) / (area + dot.abs());
    let t = x * x;
    let slope = 0.999_315_86 + t * (-0.322_279_2 + t * (0.149_013_47 - 0.040_85 * t));
    FRAC_PI_2 - (FRAC_PI_4 - x * slope).copysign(dot)
}

// Least-squares cubic fit of acos(x) / sqrt(1-x) on [0, 1].
// Quad corner angles use the two incident unit edges at each vertex.
fn quad_angle(cosine: f32) -> f32 {
    let x = cosine.abs().min(1.0);
    let slope = 1.570_656_7 + x * (-0.211_568_15 + x * (0.073_332_97 - x * 0.018_313_89));
    let angle = (1.0 - x).sqrt() * slope;
    FRAC_PI_2 - (FRAC_PI_2 - angle).copysign(cosine)
}

// Subdivision produces runs of triangle pairs (a,b,c),(a,c,d) with
// consecutive quads sharing a face centre c. Probe a bounded prefix.
// A misclassification only changes the size of the corrections.
fn has_quad_fans(triangles: &[Triangle]) -> bool {
    let probe = &triangles[..triangles.len().min(150)];
    let centres = probe
        .windows(3)
        .filter(|t| t[0][4..] == t[2][4..] && t[0][4..] == t[1][2..4])
        .count();
    centres * 6 > probe.len()
}

/// Transform one unpadded draw in place. At most 65,536 three-component
/// sums are live, and malformed indices fail before any bytes are modified.
pub(super) fn transform(vertices: &mut [u8], indices: &[u8], encode: bool) -> Result<(), String> {
    let (rows, tail) = vertices.as_chunks_mut::<24>();
    let (faces, extra) = indices.as_chunks::<6>();
    if !tail.is_empty()
        || !extra.is_empty()
        || faces.is_empty()
        || !(1..=65_536).contains(&rows.len())
    {
        return Err("Invalid normal page layout".into());
    }
    if rows
        .iter()
        .any(|row| !position(row).iter().all(|x| x.is_finite()))
    {
        return Err("Invalid position in normal page".into());
    }

    let mut sums = vec![[0.0; 3]; rows.len()];
    let quads = has_quad_fans(faces);
    let mut remaining = faces;
    while let Some((first, tail)) = remaining.split_first() {
        remaining = tail;
        let [i, j, k] = ids(first);
        if i >= sums.len() || j >= sums.len() || k >= sums.len() {
            return Err("Invalid normal triangle index".into());
        }
        let a = position(&rows[i]);
        let b = position(&rows[j]);
        let c = position(&rows[k]);
        if quads
            && let Some((second, rest)) = tail.split_first()
            && let [u, v, l] = ids(second)
            && (u, v) == (i, k)
        {
            if l >= sums.len() {
                return Err("Invalid normal quad index".into());
            }
            remaining = rest;
            let d = position(&rows[l]);
            let normal = unit(cross(sub(c, a), sub(d, b)));
            let ab = unit(sub(b, a));
            let bc = unit(sub(c, b));
            let cd = unit(sub(d, c));
            let da = unit(sub(a, d));
            accumulate(&mut sums[i], normal, quad_angle(-dot(da, ab)));
            accumulate(&mut sums[j], normal, quad_angle(-dot(ab, bc)));
            accumulate(&mut sums[k], normal, quad_angle(-dot(bc, cd)));
            accumulate(&mut sums[l], normal, quad_angle(-dot(cd, da)));
        } else {
            let ab = sub(b, a);
            let ac = sub(c, a);
            let face = cross(ab, ac);
            let area = length(face);
            if area == 0.0 || !area.is_finite() {
                continue;
            }
            let inv = 1.0 / area;
            let normal = face.map(|x| x * inv);
            let alpha = triangle_angle(area, dot(ab, ac));
            let beta = triangle_angle(area, dot(ab, sub(b, c)));
            accumulate(&mut sums[i], normal, alpha);
            accumulate(&mut sums[j], normal, beta);
            accumulate(&mut sums[k], normal, PI - alpha - beta);
        }
    }

    for (row, sum) in rows.iter_mut().zip(sums) {
        let scale = 127.0 / length(sum);
        if !scale.is_finite() {
            continue;
        }
        for (byte, axis) in row[12..15].iter_mut().zip(sum) {
            let value = scale * axis;
            let predicted = (value + 0.5_f32.copysign(value)) as i8 as u8;
            *byte = if encode {
                byte.wrapping_sub(predicted)
            } else {
                byte.wrapping_add(predicted)
            };
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(coords: Vector) -> Vertex {
        let mut row = [147; 24];
        row[..12].copy_from_slice(coords.map(f32::to_le_bytes).as_flattened());
        row
    }

    #[test]
    fn signed_residuals_use_winding_and_preserve_other_lanes() {
        let mut rows = [
            vertex([0.0; 3]),
            vertex([1.0, 0.0, 0.0]),
            vertex([0.0, 1.0, 0.0]),
            vertex([1.0, 1.0, 1.0]),
        ];
        let faces = [0_u16, 2, 1, 1, 0, 0].map(u16::to_le_bytes);
        let before = rows;
        transform(rows.as_flattened_mut(), faces.as_flattened(), true).unwrap();
        let mut expected = before;
        for row in &mut expected[..3] {
            row[14] = 147_u8.wrapping_add(127);
        }
        assert_eq!(rows, expected);
        transform(rows.as_flattened_mut(), faces.as_flattened(), false).unwrap();
        assert_eq!(rows, before);
    }

    #[test]
    fn nonplanar_quads_use_diagonals_and_corner_weights() {
        let mut rows = [
            vertex([0.0; 3]),
            vertex([1.0, 0.0, 0.0]),
            vertex([1.0, 1.0, 0.0]),
            vertex([0.0, 1.0, 0.0]),
            vertex([2.0, 0.0, 0.25]),
            vertex([2.0, 1.0, 1.0]),
        ];
        for row in &mut rows {
            row[12..15].fill(0);
        }
        let before = rows;
        let faces = [0_u16, 1, 2, 0, 2, 3, 4, 5, 2, 4, 2, 1].map(u16::to_le_bytes);
        transform(rows.as_flattened_mut(), faces.as_flattened(), false).unwrap();
        assert_eq!(
            rows.map(|r| [r[12], r[13], r[14]].map(|b| b as i8)),
            [
                [0, 0, 127],
                [-34, -20, 121],
                [-34, -20, 121],
                [0, 0, 127],
                [-64, -38, 103],
                [-64, -38, 103],
            ]
        );
        transform(rows.as_flattened_mut(), faces.as_flattened(), true).unwrap();
        assert_eq!(rows, before);
    }

    #[test]
    fn malformed_draw_is_rejected_before_write() {
        let mut rows = [vertex([0.0; 3]); 5];
        let before = rows;
        let faces = [0_u16, 1, 2, 0, 2, 3, 3, 4, 2, 3, 2, 5].map(u16::to_le_bytes);
        let indices = faces.as_flattened();
        let bytes = rows.as_flattened_mut();
        assert!(transform(&mut bytes[1..], indices, true).is_err());
        assert!(transform(bytes, &indices[..5], false).is_err());
        assert!(transform(bytes, indices, false).is_err());
        assert!(transform(bytes, &indices[18..], false).is_err());
        assert_eq!(rows, before);
        rows[0][..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(transform(rows.as_flattened_mut(), &indices[..6], true).is_err());
    }
}
