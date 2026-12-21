//! Smooth normals for the evaluated triangle/quad meshes. Blender
//! weights a quad once at each boundary corner. Its tessellation diagonal
//! belongs to the index buffer, not to the normal calculation.
use glam::Vec3;
use human_assembly::Mesh;

fn positions<const N: usize>(vertices: &[[f32; 3]], ids: [u32; N]) -> Result<[Vec3; N], String> {
    let mut points = [Vec3::ZERO; N];
    for (p, id) in points.iter_mut().zip(ids) {
        *p = Vec3::from(
            *vertices
                .get(id as usize)
                .ok_or("Invalid surface vertex index")?,
        );
    }
    Ok(points)
}

// A shared diagonal runs in opposite directions in the two loop triangles.
// Accept any cyclic rotation of either triangle and keep the original winding.
fn boundary(first: [u32; 3], second: [u32; 3]) -> Result<[u32; 4], String> {
    for i in 0..3 {
        let [a, b, c] = [first[i], first[(i + 1) % 3], first[(i + 2) % 3]];
        for j in 0..3 {
            let d = second[(j + 2) % 3];
            if second[j] == a
                && second[(j + 1) % 3] == c
                && !first.contains(&d)
                && a != b
                && b != c
                && a != c
            {
                return Ok([a, b, c, d]);
            }
        }
    }
    Err("Invalid surface quad winding or diagonal".into())
}

// Polynomial acos in the source evaluator's operation order. Fixing the
// order keeps the same result on native Rust and WebAssembly.
fn weight(cos: f32) -> f32 {
    let t = (1. - cos.abs()).max(0.);
    let x = 1. - t;
    let p =
        ((-0.021_640_95 * x + 0.077_980_48) * x - 0.213_300_99) * x + std::f32::consts::FRAC_PI_2;
    let a = t.sqrt() * p;
    if cos < 0. {
        std::f32::consts::PI - a
    } else {
        a
    }
}
// Blender evaluates Newell's method in the authored millimetre coordinates.
// Evaluating the sum in metres changes cancellation on very shallow folds.
fn accumulate<const N: usize>(normals: &mut [Vec3], ids: [u32; N], p: [Vec3; N]) {
    let p = p.map(|v| Vec3::new(v.x, -v.z, v.y) * 1000.);
    let mut edges = [Vec3::ZERO; N];
    let mut sum = Vec3::ZERO;
    let mut prev = p[N - 1];
    for (i, current) in p.into_iter().enumerate() {
        let delta = prev - current;
        let pair = prev + current;
        sum += delta * Vec3::new(pair.y, pair.z, pair.x);
        edges[i] = delta.normalize_or_zero();
        prev = current;
    }
    // sum holds Z, X, Y. Transform the result back to renderer axes.
    // Blender assigns +Z to a zero-area face. Its finite corner weight
    // still matters at coincident points, particularly on the spinal dura.
    let normal = Vec3::new(sum.y, sum.x, -sum.z)
        .try_normalize()
        .unwrap_or(Vec3::Y);
    for i in 0..N {
        let angle = weight(-edges[i].dot(edges[(i + 1) % N]));
        normals[ids[i] as usize] += normal * angle;
    }
}
/// Return normals in mesh vertex order, before material and page splits.
/// Captured polygon IDs cover each original face once or twice in order.
pub(super) fn smooth(mesh: &Mesh) -> Result<Vec<Vec3>, String> {
    smooth_at(mesh, &mesh.vertices)
}

pub(super) fn smooth_at(mesh: &Mesh, vertices: &[[f32; 3]]) -> Result<Vec<Vec3>, String> {
    if vertices.len() != mesh.vertices.len() || mesh.triangles.len() != mesh.polygon_indices.len() {
        return Err("Missing surface polygon indices".into());
    }
    let mut normals = vec![Vec3::ZERO; mesh.vertices.len()];
    let mut start = 0;
    for polygon in 0..mesh.material_slots.len() {
        let id = polygon as u32;
        if mesh.polygon_indices.get(start) != Some(&id) {
            return Err("Unexpected surface polygon order".into());
        }
        let first = mesh.triangles[start];
        if mesh.polygon_indices.get(start + 1) == Some(&id) {
            let ids = boundary(first, mesh.triangles[start + 1])?;
            accumulate(&mut normals, ids, positions(vertices, ids)?);
            start += 2;
        } else {
            accumulate(&mut normals, first, positions(vertices, first)?);
            start += 1;
        }
    }
    if start != mesh.triangles.len() {
        return Err("Unexpected surface polygon size".into());
    }
    for normal in &mut normals {
        *normal = normal.normalize_or_zero();
    }
    Ok(normals)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn warped_quad() -> Mesh {
        Mesh {
            name: String::new(),
            layer: String::new(),
            normals: Vec::new(),
            original_vertices: 4,
            original_triangles: 2,
            original_slots: 1,
            vertices: vec![[0., 0., 0.], [1., 0., 0.], [1., 1., 1.], [0., 1., 0.]],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            polygon_indices: vec![0, 0],
            material_slots: vec![0],
            materials: vec![None],
        }
    }

    #[test]
    fn diagonal_choice_does_not_change_a_warped_quad() {
        let mut mesh = warped_quad();
        let expected = Vec3::new(-1., -1., 2.).normalize();
        for triangles in [
            [[0, 1, 2], [0, 2, 3]],
            [[0, 1, 3], [2, 3, 1]],
            [[2, 3, 0], [2, 0, 1]],
        ] {
            mesh.triangles = triangles.into();
            let normals = smooth(&mesh).unwrap();
            assert_eq!(normals.len(), 4);
            for n in normals {
                assert!(n.abs_diff_eq(expected, 1e-6));
            }
        }
    }

    #[test]
    fn zero_area_face_keeps_its_corner_weight_in_source_axes() {
        let mut mesh = warped_quad();
        mesh.triangles.truncate(1);
        mesh.polygon_indices.truncate(1);
        mesh.vertices[2] = mesh.vertices[1];
        let n = smooth(&mesh).unwrap();
        assert_eq!(n[1], Vec3::Y);
        assert_eq!(n[2], Vec3::Y);
    }

    #[test]
    fn separate_triangle_faces_keep_the_crease() {
        let mut mesh = warped_quad();
        mesh.polygon_indices[1] = 1;
        mesh.material_slots.push(0);
        let normals = smooth(&mesh).unwrap();
        assert!(normals[1].abs_diff_eq(Vec3::new(0., -1., 1.).normalize(), 1e-6));
        assert!(normals[3].abs_diff_eq(Vec3::new(-1., 0., 1.).normalize(), 1e-6));
    }

    #[test]
    fn adjacent_triangle_and_quad_use_boundary_corner_angles() {
        let mut mesh = warped_quad();
        mesh.vertices[2] = [1., 1., 0.];
        mesh.vertices.push([1., 0., 1.]);
        mesh.triangles.push([1, 0, 4]);
        mesh.polygon_indices.push(1);
        mesh.material_slots.push(0);
        let normals = smooth(&mesh).unwrap();
        // The evaluator approximates acos at 45 degrees. The packed
        // result must match exactly even at that corner.
        assert_eq!(
            normals[0].to_array().map(|v| (v * 127.).round() as i8),
            [0, 57, 114]
        );
        assert!(normals[0].abs_diff_eq(Vec3::new(0., 1., 2.).normalize(), 3e-5));
        assert!(normals[1].abs_diff_eq(Vec3::new(0., 1., 1.).normalize(), 1e-6));
        assert_eq!(normals[2], Vec3::Z);
        assert_eq!(normals[4], Vec3::Y);
    }

    #[test]
    fn rejects_broken_diagonals_indices_and_polygon_runs() {
        for bad in [[0, 3, 2], [0, 2, 1], [0, 2, 4]] {
            let mut mesh = warped_quad();
            mesh.triangles[1] = bad;
            assert!(smooth(&mesh).is_err());
        }
        let mut mesh = warped_quad();
        mesh.polygon_indices.pop();
        assert!(smooth(&mesh).is_err());
        mesh.polygon_indices.push(2);
        assert!(smooth(&mesh).is_err());
        mesh.polygon_indices[1] = 0;
        mesh.triangles.push([1, 2, 3]);
        mesh.polygon_indices.push(0);
        assert!(smooth(&mesh).is_err());
    }
}
