//! Convert quads to triangle pairs for collapse. Prefer a diagonal which
//! maximizes the sum of the two projected inradii. Re-tessellation for
//! display uses the original winding and a simpler fold test instead.

use glam::{Vec2, Vec3};

use super::metric::unit;

pub(super) fn normal([a, b, c]: [Vec3; 3]) -> Vec3 {
    unit((a - b).cross(b - c))
}

pub(super) fn quad_normal([a, b, c, d]: [Vec3; 4]) -> Vec3 {
    unit((a - c).cross(b - d))
}

fn project(n: Vec3, points: [Vec3; 4]) -> [Vec2; 4] {
    let horizontal = n.truncate().length_squared();
    let (u, v) = if horizontal <= f32::EPSILON {
        (Vec3::X.copysign(Vec3::splat(n.z)), Vec3::Y)
    } else {
        let u = Vec3::new(n.y, -n.x, 0.) * horizontal.sqrt().recip();
        (u, n.cross(u))
    };
    points.map(|p| Vec2::new(u.dot(p), v.dot(p)))
}

fn first_diagonal([a, b, c, d]: [Vec3; 4]) -> bool {
    let abc = (a - b).cross(b - c);
    let bcd = (b - c).cross(c - d);
    let cda = (c - d).cross(d - a);
    let dab = (d - a).cross(a - b);
    if bcd.dot(dab) < 0. {
        return true;
    }
    if abc.dot(cda) < 0. {
        return false;
    }
    let n = cda + (c - a).cross(a - b);
    let scale = n.length();
    if scale == 0. {
        return true;
    }
    let [a, b, c, d] = project(unit(n), [a, b, c, d]);
    let area = |u: Vec2, v: Vec2, w: Vec2| (u - v).perp_dot(v - w);
    let ac = [area(c, d, a), area(c, a, b)];
    let bd = [area(b, c, d), area(b, d, a)];
    let side = |v: f32| {
        let ratio = v / scale;
        if ratio.abs() <= 1e-5 {
            0
        } else if ratio > 0. {
            1
        } else {
            -1
        }
    };
    let invalid = |[u, v]: [f32; 2]| (u >= 0.) != (v >= 0.) || u.abs().min(v.abs()) <= 1e-12;
    if side(ac[0]) + side(ac[1]) == 0 || invalid(bd) {
        return true;
    }
    if invalid(ac) {
        return false;
    }
    let [ab, bc, cd, da] = [
        (a - b).length(),
        (b - c).length(),
        (c - d).length(),
        (d - a).length(),
    ];
    let score = |areas: [f32; 2], length: f32, u: f32, v: f32| {
        areas[0].abs() / (u + length) + areas[1].abs() / (v + length)
    };
    score(ac, (a - c).length(), cd + da, ab + bc) > score(bd, (b - d).length(), bc + cd, da + ab)
}

pub(super) fn split(vertices: &[[f32; 3]], mut quad: [u32; 4]) -> [[u32; 3]; 2] {
    if !first_diagonal(quad.map(|v| Vec3::from(vertices[v as usize]))) {
        quad.rotate_left(1);
    }
    let [a, b, c, d] = quad;
    [[a, c, d], [a, b, c]]
}

pub(super) fn convex([a, b, c, d]: [Vec3; 4]) -> bool {
    let plane = (a - c).cross(b - d);
    let area = plane.length_squared();
    if area < 1e-16 {
        return false;
    }
    let [a, b, c, d] = [a, b, c, d].map(|p| p - plane * (p.dot(plane) / area));
    let dirs = [a - d, b - a, c - b, d - c];
    (0..4).all(|i| dirs[i].cross(dirs[(i + 1) % 4]).dot(plane) > 0.)
}

pub(super) fn tessellate(vertices: &[[f32; 3]], quad: [u32; 4]) -> [[u32; 3]; 2] {
    let [p, q, r, s] = quad.map(|v| Vec3::from(vertices[v as usize]));
    let [a, b, c, d] = quad;
    if (q - p).cross(r - p).dot((s - p).cross(r - p)) > 0. {
        [[a, b, d], [b, c, d]]
    } else {
        [[a, b, c], [a, c, d]]
    }
}
