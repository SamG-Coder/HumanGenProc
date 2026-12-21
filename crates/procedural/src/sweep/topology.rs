//! Side diagonals, scanline fills and consistent local vertex ordering.

use super::{Profile, SIDES, SourceSurface, Sweep, V, cross, dot, limit, normal, path, sub};

pub(super) fn quad(out: &mut Vec<[u32; 3]>, vertices: &[V], ids: [usize; 4], offset: usize) {
    let [a, b, c, d] = ids.map(|i| vertices[i]);
    let diagonal = sub(c, a);
    let [i, j, k, l] = ids.map(|index| (index + offset) as u32);
    // A folded quad requires the opposite diagonal.
    if dot(cross(sub(b, a), diagonal), cross(sub(d, a), diagonal)) > 0. {
        out.extend([[i, j, l], [j, k, l]]);
    } else {
        out.extend([[i, j, k], [i, k, l]]);
    }
}

// A planar convex ring can be filled by clipping its highest remaining
// vertex, breaking equal heights left to right in the projection plane.
fn cap(out: &mut Vec<[u32; 3]>, vertices: &[V], axis: V, offset: usize, end: bool) {
    let n = normal(axis);
    let xy = n[0] * n[0] + n[1] * n[1];
    let u = if xy > f32::EPSILON {
        let inv = 1. / xy.sqrt();
        [n[1] * inv, -n[0] * inv, 0.]
    } else {
        [n[2].signum(), 0., 0.]
    };
    let w = cross(n, u);
    let mut order: [usize; SIDES] = std::array::from_fn(|i| i);
    order.sort_unstable_by(|&i, &j| {
        dot(vertices[j], w)
            .total_cmp(&dot(vertices[i], w))
            .then_with(|| dot(vertices[i], u).total_cmp(&dot(vertices[j], u)))
            .then_with(|| i.cmp(&j))
    });
    let mut previous: [usize; SIDES] = std::array::from_fn(|i| (i + SIDES - 1) % SIDES);
    let mut next: [usize; SIDES] = std::array::from_fn(|i| (i + 1) % SIDES);
    for &i in &order[..SIDES - 2] {
        let (a, b) = (previous[i], next[i]);
        let tri = if end { [b, a, i] } else { [a, b, i] };
        out.push(tri.map(|index| (index + offset) as u32));
        previous[b] = a;
        next[a] = b;
    }
}

pub(super) fn build(sweep: &Sweep<'_>) -> Result<SourceSurface, String> {
    let outline = path::circle(sweep.radius_metres);
    let capped = sweep.profile == Profile::Capped;
    let cap_vertices = if capped {
        2 * SIDES * sweep.paths.len()
    } else {
        0
    };
    let cap_faces = if capped {
        2 * (SIDES - 2) * sweep.paths.len()
    } else {
        0
    };
    let mut vertices = vec![[0.; 3]; cap_vertices];
    let mut ends = Vec::with_capacity(cap_vertices / SIDES);
    let mut triangles = Vec::new();
    for &controls in sweep.paths {
        let tube = path::build(controls, &outline)?;
        let points = &tube.vertices;
        let base = vertices.len();
        if sweep.profile == Profile::Subdivided {
            limit::append(points, &mut vertices, &mut triangles);
            continue;
        }
        if capped {
            ends.push((base, tube.cap_axes[0], false));
            ends.push((base + points.len() - SIDES, tube.cap_axes[1], true));
        }
        for i in 0..points.len() - SIDES {
            let j = i / SIDES * SIDES + (i + SIDES - 1) % SIDES;
            quad(&mut triangles, points, [i, i + SIDES, j + SIDES, j], base);
        }
        vertices.extend(points);
    }
    // Each cap has its own ring. Fills precede the sides in reverse path order.
    if capped {
        let mut fills = Vec::with_capacity(cap_faces);
        for (index, (start, axis, end)) in ends.into_iter().rev().enumerate() {
            let offset = index * SIDES;
            vertices.copy_within(start..start + SIDES, offset);
            cap(
                &mut fills,
                &vertices[offset..offset + SIDES],
                axis,
                offset,
                end,
            );
        }
        triangles.splice(..0, fills);
    }
    Ok(SourceSurface {
        positions_mm: vertices,
        triangles,
    })
}
