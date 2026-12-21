//! Evaluate a neutral rigid bone from standing millimetre landmarks.
//!
//! At rest every pose equals its bind. The study builds the local bone
//! frame in its parent's basis before multiplying through the hierarchy.
//! Both that step and applying the inverse bind round at f32 precision.
//! Reproduce them before the export conversion to metres.

use glam::{Mat3, Vec3, vec3};

#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    axes: Mat3,
    origin: Vec3,
}

impl Frame {
    pub(super) const IDENTITY: Self = Self {
        axes: Mat3::IDENTITY,
        origin: Vec3::ZERO,
    };

    fn translated(self, delta: Vec3) -> Vec3 {
        // The original homogeneous matrix product sums in pairs.
        (self.axes.x_axis * delta.x + self.axes.y_axis * delta.y)
            + (self.axes.z_axis * delta.z + self.origin)
    }

    fn neutral(self) -> Self {
        let x = self.axes.x_axis;
        let y = self.axes.y_axis;
        let z = self.axes.z_axis;
        let t = self.origin;
        // Cofactor inverse at the tail. The original mathutils inverse
        // divided each term by det, without a shared rounded reciprocal.
        let det = x.dot(y.cross(z));
        let inv = Mat3::from_cols(y.cross(z) / det, z.cross(x) / det, x.cross(y) / det).transpose();
        let translation = vec3(-y.dot(z.cross(t)), x.dot(z.cross(t)), -x.dot(y.cross(t))) / det;
        Self {
            axes: self.axes * inv,
            origin: self.translated(translation),
        }
    }

    pub(super) fn export(self, p: Vec3) -> [f32; 3] {
        let q = self.axes * p + self.origin;
        [q.x, q.z, -q.y].map(|v| (f64::from(v) / 1000.) as f32)
    }

    /// Newell's signed projected areas in the same millimetre coordinates
    /// that the renderer recovers from the exported surface.
    fn areas(self, points: [Vec3; 3]) -> Vec3 {
        use glam::Vec3Swizzles;
        let [a, b, c] = points.map(|p| {
            let [x, z, y] = self.export(p);
            vec3(x, -y, z) * 1000.
        });
        let edge = |p: Vec3, q: Vec3| (p - q).yzx() * (p + q).zxy();
        edge(c, a) + edge(a, b) + edge(b, c)
    }

    /// A neutral bind is mathematically the identity. On a narrow triangle,
    /// even a uniform one-ulp translation can reverse a projected area due
    /// to cancellation in f32. Keep the entire tooth unparented if a
    /// nonzero component would change sign at SNORM8 precision.
    fn stable_rest(self, mesh: &crate::Surface) -> Self {
        let packed = |v: Vec3| (v.normalize_or_zero() * f32::from(i8::MAX)).round();
        for &face in &mesh.triangles {
            let points = face.map(|i| Vec3::from(mesh.vertices[i as usize]));
            let before = Self::IDENTITY.areas(points);
            let after = self.areas(points);
            if (before * after).min_element() < 0.
                && (packed(before) * packed(after)).min_element() < 0.
            {
                return Self::IDENTITY;
            }
        }
        self
    }
}

#[derive(Clone, Copy)]
struct Bone {
    frame: Frame,
    tail: Vec3,
    length: f32,
}

impl Bone {
    const ROOT: Self = Self {
        frame: Frame::IDENTITY,
        tail: Vec3::ZERO,
        length: 0.,
    };

    // Restrict the homogeneous 2x2 block determinant to an affine input.
    // This evaluation order differs from the 3x3 edit matrix inverse.
    fn parent_inverse(self) -> Mat3 {
        let m = self.frame.axes;
        let [a, d, g] = m.x_axis.to_array();
        let [b, e, h] = m.y_axis.to_array();
        let [c, f, i] = m.z_axis.to_array();
        let det = (a * e - b * d) * i - ((e * g - d * h) * c + (a * h - b * g) * f);
        adjugate(m) * det.recip()
    }

    fn child(self, head: Vec3, tail: Vec3) -> Self {
        let inverse = self.parent_inverse();
        let local_head = inverse * (head - self.tail);
        let local_tail = inverse * (tail - self.tail);
        let local = local_tail - local_head;
        let normal = (tail - head).normalize();
        let edit = rotation(normal, 0.);
        let inverse_edit = adjugate(edit) * edit.row(0).dot(edit.row(1).cross(edit.row(2))).recip();
        let direction = local.normalize();
        let initial = self.frame.axes * rotation(direction, 0.);
        let relative = inverse_edit * initial.z_axis;
        let local_roll = -crate::field_math::atan2(relative.x, relative.z);
        let offset = local_head + Vec3::Y * self.length;
        Self {
            frame: Frame {
                axes: self.frame.axes * rotation(direction, local_roll),
                origin: self.frame.translated(offset),
            },
            tail,
            length: local.length(),
        }
    }

    fn neutral(self) -> Frame {
        Frame {
            axes: self.frame.axes,
            origin: self.frame.origin + self.frame.axes.y_axis * self.length,
        }
        .neutral()
    }
}

fn adjugate(m: Mat3) -> Mat3 {
    let x = m.x_axis;
    let y = m.y_axis;
    let z = m.z_axis;
    Mat3::from_cols(y.cross(z), z.cross(x), x.cross(y)).transpose()
}

fn rotation(n: Vec3, roll: f32) -> Mat3 {
    // Minimal rotation carrying +Y to n, followed by roll about n.
    let [x, y, z] = n.to_array();
    let theta = 1. + y;
    let d = x * x + z * z;
    let initial = if theta <= 0.0061 && d <= 0.00025_f32.powi(2) {
        Mat3::from_diagonal(vec3(-1., -1., 1.))
    } else {
        let t = if theta <= 0.0061 {
            d * 0.5 + d * d * 0.125
        } else {
            theta
        };
        Mat3::from_cols(
            vec3(1. - x * x / t, -x, -x * z / t),
            n,
            vec3(-x * z / t, -z, 1. - z * z / t),
        )
    };
    if roll == 0. {
        return initial;
    }
    let (s, c) = f64::from(roll).sin_cos();
    let (s, c) = (s as f32, c as f32);
    let spin = Mat3::from_cols(
        vec3(c, z * s, -y * s),
        vec3(-z * s, c, x * s),
        vec3(y * s, -x * s, c),
    );
    let projection = Mat3::from_cols(n * x, n * y, n * z);
    (spin + projection * (1. - c)) * initial
}

/// Rest parents for rigid objects on either side of the jaw joint.
pub(super) struct Jaws {
    cranium: Bone,
    mandible: Bone,
}

impl Jaws {
    /// Walk from the mandible back to the root in the export's parent-first
    /// order. Skip the regional bones, controls and unrelated limb chains.
    pub(super) fn from_axes(csv: &str) -> Result<Self, String> {
        let mut chain = Vec::new();
        let mut key = "Mandible";
        for row in csv.lines().rev() {
            let mut fields = row.split(',');
            let Some(name) = fields.next().filter(|&name| name == key) else {
                continue;
            };
            fields.next(); // node kind
            key = fields.next().ok_or("Missing jaw parent")?;
            let mut coordinate = || {
                fields
                    .next()
                    .and_then(|field| field.parse::<f32>().ok())
                    .filter(|x| x.is_finite())
                    .ok_or_else(|| format!("Missing rig coordinate for {name}"))
            };
            let head = vec3(coordinate()?, coordinate()?, coordinate()?);
            let tail = vec3(coordinate()?, coordinate()?, coordinate()?);
            if fields.next().is_some() || head.distance_squared(tail) < 1e-4 {
                return Err(format!("Invalid rig axis for {name}"));
            }
            chain.push((name, head, tail));
            if key.is_empty() {
                break;
            }
        }
        if !key.is_empty() {
            return Err(format!("Missing jaw ancestor {key}"));
        }

        let mut parent = Bone::ROOT;
        let mut cranium = None;
        for (name, head, tail) in chain.into_iter().rev() {
            // The axial hinge frames all use +Z, so their edit roll is zero.
            parent = parent.child(head, tail);
            if !parent.frame.axes.is_finite() || !parent.frame.origin.is_finite() {
                return Err(format!("Invalid rest frame for {name}"));
            }
            if name == "Cranium" {
                cranium = Some(parent);
            }
        }
        Ok(Self {
            cranium: cranium.ok_or("Missing cranium in jaw hierarchy")?,
            mandible: parent,
        })
    }

    /// motion/axial.py binds a tooth to a one-millimetre vertical segment
    /// at the bounding centre of the finished surface. The centre is
    /// evaluated in f64 before the two edit-bone points are stored as f32.
    pub(super) fn tooth(&self, upper: bool, mesh: &crate::Surface) -> Frame {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        for &p in &mesh.vertices {
            min = min.min(Vec3::from(p));
            max = max.max(Vec3::from(p));
        }
        let head = (min.as_dvec3() + max.as_dvec3()) * 0.5;
        let tail = head + glam::DVec3::Z;
        let parent = if upper { self.cranium } else { self.mandible };
        parent
            .child(head.as_vec3(), tail.as_vec3())
            .neutral()
            .stable_rest(mesh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_translation_preserves_projected_orientation() {
        // A synthetic triangle with its tip just off the midpoint of the
        // opposite edge. A one-ulp shift in height changes Newell's X sign.
        let z = 1024_f32;
        let pose = Frame {
            origin: Vec3::Z * (z * f32::EPSILON),
            ..Frame::IDENTITY
        };
        let mut mesh = crate::Surface {
            vertices: vec![[0., 0., z], [0., 0.2, z + 0.4], [0.001, 0.1, z + 0.2]],
            triangles: vec![[0, 1, 2]],
        };
        assert_eq!(pose.stable_rest(&mesh).origin, Vec3::ZERO);
        // The same displacement is safe for a wide triangle.
        mesh.vertices[2] = [0.5, 0.1, z];
        assert_eq!(pose.stable_rest(&mesh).origin, pose.origin);
    }
}
