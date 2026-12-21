use glam::{Vec3, Vec3Swizzles};

fn unit(v: Vec3) -> Vec3 {
    if v.length_squared() <= 1e-35 {
        Vec3::ZERO
    } else {
        v / v.length()
    }
}

/// Newell face normals, weighted by the interior corner angle at each point.
/// The reprojected mesh has quads and the relief pass has triangles and quads.
pub fn normals<'a>(points: &[[f32; 3]], faces: impl Iterator<Item = &'a [u32]>) -> Vec<Vec3> {
    let mut sums = vec![Vec3::ZERO; points.len()];
    let get = |index: u32| Vec3::from(points[index as usize]);
    for corners in faces {
        let mut normal = Vec3::ZERO;
        let mut prev = get(*corners.last().unwrap());
        for &id in corners {
            let current = get(id);
            normal += (prev - current).yzx() * (prev + current).zxy();
            prev = current;
        }
        let normal = normal.try_normalize().unwrap_or(Vec3::Z);
        for (i, &id) in corners.iter().enumerate() {
            let current = get(id);
            let next = get(corners[(i + 1) % corners.len()]);
            let cos = unit(prev - current).dot(unit(next - current));
            sums[id as usize] += normal * super::corner_angle(cos);
            prev = current;
        }
    }
    for v in &mut sums {
        *v = unit(*v);
    }
    sums
}
