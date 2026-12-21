//! Correct local foldovers in a covered rest draw. Leave the registered
//! source, the index order, the face and the rest of the surface alone.
//! A normal flip alone would still leave overlapping triangles for rays.
use super::Draw;
use glam::Vec3;

fn area([a, b, c]: [Vec3; 3]) -> Vec3 {
    (b - a).cross(c - a)
}

fn triangles(indices: &[u32]) -> impl Iterator<Item = [usize; 3]> + '_ {
    indices
        .chunks_exact(3)
        .map(|t| [t[0], t[1], t[2]].map(|i| i as usize))
}

pub(super) fn relax(draw: &mut Draw) -> Result<(), String> {
    let points: Vec<_> = draw
        .vertices
        .iter()
        .map(|v| Vec3::from_slice(v) * 1000.)
        .collect();
    let mut normal: Vec<_> = draw
        .vertices
        .iter()
        .map(|v| Vec3::from_slice(&v[4..]))
        .collect();
    let mut active = vec![false; points.len()];
    // Skip the head. A closed mouth has opposed normals by construction.
    for f in triangles(&draw.indices) {
        if f.iter()
            .all(|&i| f32::from_bits(draw.registered[i][1]) < 1.44)
            && area(f.map(|i| points[i])).dot(f.map(|i| normal[i]).iter().sum()) < 0.
        {
            for i in f {
                active[i] = true;
            }
        }
    }
    let ids: Vec<_> = (0..active.len()).filter(|&i| active[i]).collect();
    if ids.is_empty() {
        return Ok(());
    }
    if ids.len() > 256 {
        return Err("Unexpected folded rest topology".into());
    }

    let faces: Vec<_> = triangles(&draw.indices)
        .filter(|f| f.iter().any(|&i| active[i]))
        .collect();
    let mut reference = vec![Vec3::ZERO; points.len()];
    for &f in &faces {
        let cross = area(f.map(|i| points[i]));
        for i in f {
            reference[i] += cross;
        }
    }
    // A normal on a collapsed fan can itself be the outlier. Borrow
    // its neighbours' directions only when the area normal disagrees.
    let mut outliers = Vec::new();
    for &i in &ids {
        if normal[i].dot(reference[i].normalize_or_zero()) < 0.89 {
            normal[i] = Vec3::ZERO;
            outliers.push(i);
        }
    }
    let planes: Vec<_> = faces
        .iter()
        .map(|f| {
            f.map(|i| normal[i])
                .iter()
                .sum::<Vec3>()
                .normalize_or_zero()
        })
        .collect();
    let mut position = points.clone();
    // Project the signed area constraints in millimetres. A small altitude
    // margin protects against quantisation without broadening fine features.
    for _ in 0..64 {
        let mut worst = 0.0f32;
        for (&f, &n) in faces.iter().zip(&planes) {
            let [a, b, c] = f.map(|i| position[i]);
            let mut grad = [b - c, c - a, a - b].map(|d| d.cross(n));
            let span = grad.iter().map(|g| g.length_squared()).fold(0., f32::max);
            let margin = (0.10 * span.sqrt()).min(0.04 * span);
            let error = margin - area([a, b, c]).dot(n);
            if error <= 0. {
                continue;
            }
            worst = worst.max(error);
            for (g, i) in grad.iter_mut().zip(f) {
                if !active[i] {
                    *g = Vec3::ZERO;
                }
            }
            let denom = grad
                .iter()
                .map(|g| g.length_squared())
                .sum::<f32>()
                .max(1e-7);
            for (g, i) in grad.into_iter().zip(f) {
                position[i] += g * (error / denom);
            }
        }
        if worst < 0.001 {
            break;
        }
    }
    for &i in &outliers {
        let neighbours = faces
            .iter()
            .filter(|f| f.contains(&i))
            .flat_map(|f| *f)
            .filter(|&j| i != j);
        normal[i] = neighbours
            .map(|j| normal[j])
            .sum::<Vec3>()
            .normalize_or_zero();
    }
    if ids
        .iter()
        .any(|&i| position[i].distance_squared(points[i]) > 4. || normal[i] == Vec3::ZERO)
        || faces
            .iter()
            .any(|&f| area(f.map(|i| position[i])).dot(f.map(|i| normal[i]).iter().sum()) <= 0.)
    {
        return Err("Rest surface needs more than a local fold correction".into());
    }
    for i in ids {
        draw.vertices[i][..3].copy_from_slice(&(position[i] * 0.001).to_array());
        draw.vertices[i][4..7].copy_from_slice(&normal[i].to_array());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projects_an_inverted_sliver_without_changing_other_points() {
        let positions = [
            [0., 0., 0.],
            [0.002, 0., 0.],
            [0.001, -0.0001, 0.],
            [0., 0.003, 0.],
        ];
        let mut draw = Draw {
            original_count: 4,
            registered: vec![[0; 6]; 4],
            vertices: positions
                .iter()
                .map(|&[x, y, z]| [x, y, z, 1., 0., 0., 1., 0., 0., 0., 0., 0.])
                .collect(),
            indices: vec![0, 1, 2, 0, 2, 3, 2, 1, 3],
        };
        relax(&mut draw).unwrap();
        assert_eq!(&draw.vertices[3][..3], &positions[3]);
        assert!(
            triangles(&draw.indices)
                .all(|f| area(f.map(|i| Vec3::from_slice(&draw.vertices[i]))).z > 0.)
        );
        let once = draw.vertices.clone();
        relax(&mut draw).unwrap();
        assert_eq!(once, draw.vertices);
    }
}
