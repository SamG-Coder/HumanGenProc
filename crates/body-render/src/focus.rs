//! Close-ups orbit the moving landmark. Coordinates are T09 replacement
//! bounds in engine metres. Bone indices are from the pinned HGW1 palette.
use crate::{Pose, Renderer};
use glam::{Quat, Vec3};

#[derive(Clone, Copy)]
pub enum Focus {
    Height(f32),
    Mouth,
    Hand { left: bool },
    Foot { left: bool },
    Feet,
}

fn transport(point: Vec3, real: [f32; 4], dual: [f32; 4]) -> Vec3 {
    let q = Quat::from_array(real);
    let t = Quat::from_array(dual) * q.conjugate();
    q * point + 2. * Vec3::new(t.x, t.y, t.z)
}

impl Renderer {
    /// Use the same pose and stature offsets as the mesh. This needs no
    /// depth readback and never loads internal layers to find a joint.
    pub(super) fn focus_point(&self, focus: Focus, delta: f32) -> Vec3 {
        let offset = |point: Vec3, walk_id, preview_id| match self.pose {
            Pose::Rest => point,
            Pose::Walk(t) if self.has_walk() => {
                let (q, d) = self.recorded.anchor_pose(t, walk_id);
                transport(point, q, d)
            }
            pose => {
                let rows = match pose {
                    Pose::Walk(t) => crate::motion::walk(t),
                    Pose::Idle(t) => crate::motion::idle(t),
                    Pose::Look(t) => crate::motion::look(t),
                    Pose::Rest => unreachable!(),
                };
                transport(point, rows[2 * preview_id], rows[2 * preview_id + 1])
            }
        };
        let side = |left: bool| if left { 1. } else { -1. };
        let foot = |left| {
            // Third metatarsal.
            offset(
                Vec3::new(0.096 * side(left), 0.018, 0.143),
                if left { 56 } else { 57 },
                if left { 7usize } else { 15usize },
            )
        };
        let mut at = match focus {
            Focus::Height(y) => return Vec3::new(0., y, 0.),
            Focus::Mouth => offset(Vec3::new(0., 1.528, 0.111), 14, 3),
            // Third metacarpal. Keep the tips and part of the wrist in frame.
            Focus::Hand { left } => offset(
                Vec3::new(0.255 * side(left), 0.746, 0.024),
                if left { 46 } else { 47 },
                if left { 11 } else { 19 },
            ),
            Focus::Foot { left } => foot(left),
            Focus::Feet => {
                let mut centre = (foot(true) + foot(false)) * 0.5;
                centre.z -= 0.05;
                centre
            }
        };
        if matches!(focus, Focus::Hand { .. }) {
            let d = human_life::height::offsets(delta);
            at.y += d[2] - 110. * d[3] / 230.;
        } else {
            at.y = human_life::height::map_height(at.y, delta);
        }
        at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tracking_uses_the_same_rotation_and_translation_as_the_skin() {
        let q = Quat::from_rotation_y(-0.73);
        let t = Vec3::new(0.24, -0.18, 0.009);
        let d = Quat::from_xyzw(t.x, t.y, t.z, 0.) * q * 0.5;
        let x = Vec3::new(-0.146, 0.084, 0.6);
        assert!(transport(x, q.to_array(), d.to_array()).distance(q * x + t) < 1e-6);
    }
}
