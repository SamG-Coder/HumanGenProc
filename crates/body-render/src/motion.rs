//! In-place motion for the canonical studio assembly. +X is the subject's
//! left, +Y up, +Z forward. Each transform takes a rest point to posed metres.
//!
//! The walk is a periodic approximation to the local PSN511-motion retarget.
//! The axial and arm curves use rounded low-order harmonic fits across strides
//! of the retargeted walk, including its marker-based shoulder, elbow, wrist
//! and head corrections. A sustained change in head inclination in that take
//! is omitted to avoid snapping back at the loop. Foot placement, stride and
//! rollover are refitted to the model's own sole. Idle and look are authored
//! gestures. This simplified rig approximates the original constraints and
//! cannot establish the historical individual's movements.

mod stride;

use glam::{Quat, Vec3};
use std::f32::consts::TAU;

/// Time per left-to-left stride. The reference has 73 samples at 60 Hz.
pub const WALK_SECONDS: f32 = 73. / 60.;
pub const IDLE_SECONDS: f32 = 4.4;
pub const LOOK_SECONDS: f32 = 6.0;
pub const ROWS: usize = 40;

/// Dual quaternions for motion.wgsl, real then dual XYZW per bone.
/// Pelvis, chest, neck, head, then left and right groups of thigh, shin,
/// foot, toes, clavicle, upper arm, forearm and hand.
pub type Palette = [[f32; 4]; ROWS];

const fn mm(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x * 0.001, y * 0.001, z * 0.001)
}

// Fitted joint centres from research/reference/PSN511-motion/checks/nodes.csv.
// Keep the two sides' small differences in lengths and axes.
const PELVIS: Vec3 = mm(0.484, 906.211, 0.012);
const LUMBAR: Vec3 = mm(0., 1062.88, -13.);
const NECK: Vec3 = mm(0., 1451.181, -15.);
const SKULL: Vec3 = mm(0.002, 1602.82, -9.697);

struct Side {
    sign: f32,
    base: usize,
    hip: Vec3,
    knee: Vec3,
    ankle: Vec3,
    clavicle: Vec3,
    shoulder: Vec3,
    elbow: Vec3,
    wrist: Vec3,
    elbow_axis: Vec3,
    radial_head: Vec3,
    ulnar_head: Vec3,
}

const LEFT: Side = Side {
    sign: 1.,
    base: 4,
    hip: mm(88.149, 905.435, 0.),
    knee: mm(81., 479.581, -7.235),
    ankle: mm(79., 57.944, -0.687),
    clavicle: mm(21.471, 1411.33, 75.489),
    shoulder: mm(175.038, 1408.929, 0.016),
    elbow: mm(211.5, 1111.492, -6.020),
    wrist: mm(245.406, 853.789, 9.757),
    radial_head: mm(221.947, 1092.351, -10.877),
    ulnar_head: mm(228.089, 860., 10.254),
    elbow_axis: Vec3::new(0.99846, -0.03579, 0.04235),
};
const RIGHT: Side = Side {
    sign: -1.,
    base: 12,
    hip: mm(-87.181, 906.987, 0.024),
    knee: mm(-81., 478.517, -5.360),
    ankle: mm(-79., 58.164, -0.766),
    clavicle: mm(-20.360, 1417.253, 74.096),
    shoulder: mm(-175.034, 1408.881, 0.014),
    elbow: mm(-211.5, 1111.433, -7.499),
    wrist: mm(-243.605, 851.953, 9.690),
    radial_head: mm(-221.969, 1092.766, -11.975),
    ulnar_head: mm(-227.902, 859.996, 9.911),
    elbow_axis: Vec3::new(0.99459, 0.04275, -0.09471),
};

#[derive(Clone, Copy)]
struct Bone {
    rotation: Quat,
    translation: Vec3,
}

impl Bone {
    const REST: Self = Self {
        rotation: Quat::IDENTITY,
        translation: Vec3::ZERO,
    };

    fn bind(at: Vec3, to: Vec3, rotation: Quat) -> Self {
        let rotation = rotation.normalize();
        Self {
            rotation,
            translation: to - rotation * at,
        }
    }

    fn apply(self, p: Vec3) -> Vec3 {
        self.rotation * p + self.translation
    }

    fn joint(self, at: Vec3, orientation: Quat) -> Self {
        Self::bind(at, self.apply(at), orientation)
    }
}

type Skeleton = [Bone; ROWS / 2];

fn pack(bones: Skeleton) -> Palette {
    let mut rows = [[0.; 4]; ROWS];
    for (pair, b) in rows.chunks_exact_mut(2).zip(bones) {
        let q = b.rotation;
        let q = if q.w < 0. { -q } else { q };
        let t = b.translation * 0.5;
        pair[0] = q.to_array();
        pair[1] = (Quat::from_xyzw(t.x, t.y, t.z, 0.) * q).to_array();
    }
    rows
}

fn cycle(phase: f32) -> f32 {
    if phase.is_finite() {
        phase.rem_euclid(1.)
    } else {
        0.
    }
}

fn smooth(start: f32, end: f32, phase: f32) -> f32 {
    let x = ((phase - start) / (end - start)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

fn pitch(deg: f32) -> Quat {
    Quat::from_rotation_x(deg.to_radians())
}
fn yaw(deg: f32) -> Quat {
    Quat::from_rotation_y(deg.to_radians())
}
fn roll(deg: f32) -> Quat {
    Quat::from_rotation_z(deg.to_radians())
}
fn axis(v: Vec3, deg: f32) -> Quat {
    Quat::from_axis_angle(v.normalize(), deg.to_radians())
}

fn torso(rig: &mut Skeleton, chest: Quat, head: Quat, rise: Vec3) {
    rig[1] = Bone::bind(LUMBAR, rig[0].apply(LUMBAR) + rise, chest);
    rig[2] = rig[1].joint(NECK, chest.slerp(head, 0.48));
    rig[3] = rig[2].joint(SKULL, head);
}

struct Arm {
    raise: f32,
    open: f32,
    twist: f32,
    bend: f32,
    pronate: f32,
}

fn arm(rig: &mut Skeleton, side: &Side, motion: Arm) {
    let s = side.sign;
    let chest = rig[1];
    let i = side.base + 4;
    let lift = motion.raise;
    let girdle = chest.rotation * yaw(-0.10 * s * lift) * roll(0.045 * s * lift);
    rig[i] = chest.joint(side.clavicle, girdle);
    let upper = chest.rotation
        * roll(s * motion.open)
        * pitch(-lift)
        * axis(side.shoulder - side.elbow, s * motion.twist);
    rig[i + 1] = rig[i].joint(side.shoulder, upper);
    let bent = upper * axis(side.elbow_axis, -motion.bend);
    // The wrist follows the radius about the line through the radial and
    // ulnar heads. Aim at that point while retaining forearm length.
    let pronation = axis(side.radial_head - side.ulnar_head, -s * motion.pronate);
    let target = side.ulnar_head + pronation * (side.wrist - side.ulnar_head);
    let forearm = side.wrist - side.elbow;
    let swing = Quat::from_rotation_arc(forearm.normalize(), (target - side.elbow).normalize());
    let twist = axis(forearm, 0.23 * s * motion.pronate);
    rig[i + 2] = rig[i + 1].joint(side.elbow, bent * swing * twist);
    rig[i + 3] = rig[i + 2].joint(side.wrist, bent * pronation);
}

fn standing(phase: f32, looking: bool) -> Palette {
    let t = cycle(phase);
    let breath = 0.5 - 0.5 * (TAU * t).cos();
    let sway = (TAU * t).sin();
    let mut turn = 0.;
    let mut nod = 0.;
    if looking {
        turn = 33. * (smooth(0.06, 0.23, t) - smooth(0.35, 0.54, t))
            - 24. * (smooth(0.46, 0.63, t) - smooth(0.76, 0.94, t));
        nod = 6. * (smooth(0.22, 0.3, t) - smooth(0.3, 0.39, t))
            + 3. * (smooth(0.66, 0.72, t) - smooth(0.72, 0.8, t));
    }
    let mut rig = [Bone::REST; ROWS / 2];
    let chest = yaw(0.14 * turn + 0.45 * sway) * roll(0.42 * sway) * pitch(0.7 * breath);
    let head =
        yaw(turn + 0.7 * sway) * roll(-0.06 * turn - 0.35 * sway) * pitch(nod - 0.6 * breath);
    torso(
        &mut rig,
        chest,
        head,
        mm(1.8 * sway, 5.2 * breath, 1.6 * breath),
    );
    for side in [&LEFT, &RIGHT] {
        let s = side.sign;
        arm(
            &mut rig,
            side,
            Arm {
                raise: -3. + 0.8 * breath + 0.5 * s * sway,
                open: 1.65 + 0.4 * breath,
                twist: -3. + s * 1.2 * sway,
                bend: 10. + s + 1.7 * breath,
                pronate: 67. + s * sway,
            },
        );
    }
    pack(rig)
}

/// A single breath. The normalized phase wraps at one.
pub fn idle(phase: f32) -> Palette {
    standing(phase, false)
}

/// A pair of glances, with a small nod and shoulder follow-through.
pub fn look(phase: f32) -> Palette {
    standing(phase, true)
}

/// One left-to-left stride, with left heel strike at phase zero.
pub fn walk(phase: f32) -> Palette {
    stride::sample(cycle(phase))
}

#[cfg(test)]
mod tests;
