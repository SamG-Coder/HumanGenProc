//! Frame-local port of the saved Blender Skin tension and compression graph.
//! Inputs use local millimetres and polygon corner order, before privacy geometry.

pub type Point = [f32; 3];

fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}

fn length([x, y, z]: Point) -> f32 {
    (x * x + y * y + z * z).sqrt()
}

/// Each corner samples its successor in the same polygon. Blender averages
/// those outgoing corrections on the point domain before each position update.
/// Exclude downstream modifiers from faces. Unreferenced vertices stay fixed.
pub fn solve_mm(
    reference: &[Point],
    posed: &[Point],
    faces: &[&[u32]],
    resistance: f32,
) -> Result<Vec<Point>, String> {
    if reference.len() != posed.len()
        || posed.is_empty()
        || faces.is_empty()
        || !(0.0..=1.0).contains(&resistance)
        || !reference
            .iter()
            .chain(posed)
            .flatten()
            .all(|x| x.is_finite())
    {
        return Err("Invalid rest, pose or skin resistance".into());
    }
    let mut edges = Vec::new();
    let mut count = vec![0u32; posed.len()];
    for face in faces {
        if face.len() < 3 || face.iter().any(|&i| i as usize >= posed.len()) {
            return Err("Invalid corner index or polygon size".into());
        }
        for (i, &a) in face.iter().enumerate() {
            let b = face[(i + 1) % face.len()] as usize;
            let a = a as usize;
            let rest = length(sub(reference[b], reference[a]));
            if !rest.is_finite() || rest == 0.0 {
                return Err("Invalid rest edge".into());
            }
            edges.push((a, b, rest));
            count[a] += 1;
        }
    }
    let mut current = posed.to_vec();
    if resistance == 0.0 {
        return Ok(current);
    }
    let mut offsets = vec![[0.0; 3]; current.len()];
    for _ in 0..4 {
        offsets.fill([0.0; 3]);
        for &(a, b, rest) in &edges {
            let d = sub(current[b], current[a]);
            let len = length(d);
            if len == 0.0 {
                continue;
            }
            let extension = (len / rest - 1.0).max(0.0);
            let k = (extension * 2.0 + 0.24).min(0.92);
            let correction = (1.0 - rest / len) * k * resistance * (3.0 / rest.max(2.5));
            for (v, delta) in offsets[a].iter_mut().zip(d) {
                *v += correction * delta;
            }
        }
        for ((point, offset), &degree) in current.iter_mut().zip(&offsets).zip(&count) {
            if degree == 0 {
                continue;
            }
            let weight = 1.0 / degree as f32;
            for (x, delta) in point.iter_mut().zip(offset) {
                *x += weight * delta;
                if !x.is_finite() {
                    return Err("Nonfinite skin displacement".into());
                }
            }
        }
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;
    const FACE: &[&[u32]] = &[&[0, 1, 2]];
    const BASE: [Point; 3] = [[0., 0., 0.], [4., 0., 0.], [0., 4., 0.]];

    #[test]
    fn rest_and_disabled_are_exact() {
        let mut moved = BASE;
        moved[0][0] = 1.;
        assert_eq!(solve_mm(&BASE, &BASE, FACE, 1.).unwrap(), BASE);
        assert_eq!(solve_mm(&BASE, &moved, FACE, 0.).unwrap(), moved);
    }

    #[test]
    fn reject_invalid_inputs() {
        assert!(solve_mm(&BASE, &BASE, FACE, f32::NAN).is_err());
        assert!(solve_mm(&BASE, &BASE, &[&[0, 1, 3]], 0.5).is_err());
        assert!(solve_mm(&BASE, &BASE, &[&[0, 0, 1]], 0.5).is_err());
    }

    #[test]
    fn strain_response_depends_on_corner_order() {
        let mut moved = BASE;
        moved[1][0] = 6.;
        let a = solve_mm(&BASE, &moved, FACE, 0.68).unwrap();
        let b = solve_mm(&BASE, &moved, &[&[0, 2, 1]], 0.68).unwrap();
        assert!(a[0][0] > 0. && a[1][0] < 6.);
        assert_ne!(a, b);
    }
}
