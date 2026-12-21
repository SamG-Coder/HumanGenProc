//! Garland & Heckbert's plane-distance error metric. All coordinates feeding
//! a plane belong to the original modelling space. Moving the origin or
//! rescaling partway through changes the rounding of small costs.

use glam::{DVec3, Vec3};

/// The ten independent coefficients of a symmetric homogeneous matrix.
/// `coupling` stores the xy, xz and yz entries in that order.
#[derive(Clone, Copy, Default)]
pub(super) struct Quadric {
    diagonal: DVec3,
    coupling: DVec3,
    linear: DVec3,
    constant: f64,
}

impl std::ops::Add for Quadric {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self {
            diagonal: self.diagonal + rhs.diagonal,
            coupling: self.coupling + rhs.coupling,
            linear: self.linear + rhs.linear,
            constant: self.constant + rhs.constant,
        }
    }
}

impl Quadric {
    pub fn plane(n: DVec3, centre: Vec3, weight: f64) -> Self {
        let d = -n.dot(centre.as_dvec3());
        Self {
            diagonal: n * n * weight,
            coupling: DVec3::new(n.x * n.y, n.x * n.z, n.y * n.z) * weight,
            linear: n * d * weight,
            constant: d * d * weight,
        }
    }

    /// Solve Qp = -l using the reciprocal basis of Q. A nearly planar
    /// neighbourhood has no unique solution, so bisect the edge there.
    pub fn minimum(self, a: Vec3, b: Vec3) -> DVec3 {
        let [xx, yy, zz] = self.diagonal.to_array();
        let [xy, xz, yz] = self.coupling.to_array();
        let x = DVec3::new(xx, xy, xz);
        let y = DVec3::new(xy, yy, yz);
        let z = DVec3::new(xz, yz, zz);
        let cofactor = y.cross(z);
        let det = x.dot(cofactor);
        if det.abs() <= 1e-8 {
            return (a.as_dvec3() + b.as_dvec3()) * 0.5;
        }
        let inv = det.recip();
        let solve = |v: DVec3| -(v * inv).dot(self.linear);
        DVec3::new(solve(cofactor), solve(z.cross(x)), solve(x.cross(y)))
    }

    /// Evaluate the upper triangle in row order. Combining the endpoint
    /// matrices before this sum loses precision on nearly flat patches.
    pub fn distance_squared(&self, p: DVec3) -> f64 {
        let [x, y, z] = p.to_array();
        let [xx, yy, zz] = self.diagonal.to_array();
        let [xy, xz, yz] = self.coupling.to_array();
        xx * (x * x)
            + 2. * xy * (x * y)
            + 2. * xz * (x * z)
            + 2. * self.linear.x * x
            + yy * (y * y)
            + 2. * yz * (y * z)
            + 2. * self.linear.y * y
            + zz * (z * z)
            + 2. * self.linear.z * z
            + self.constant
    }
}

pub(super) fn unit(v: Vec3) -> Vec3 {
    let d = v.length_squared();
    if d > 1e-35 {
        v * d.sqrt().recip()
    } else {
        Vec3::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intersect_planes_or_bisect_a_flat_edge() {
        let a = Vec3::new(1., 0., -2.);
        let b = Vec3::new(-3., 0., 4.);
        let plane = Quadric::plane(DVec3::Y, a, 1.);
        assert_eq!(plane.minimum(a, b), DVec3::new(-1., 0., 1.));
        let corner = plane + Quadric::plane(DVec3::X, a, 1.) + Quadric::plane(DVec3::Z, b, 1.);
        let p = corner.minimum(a, b);
        assert_eq!(p, DVec3::new(1., 0., 4.));
        assert_eq!(corner.distance_squared(p), 0.);
    }
}
