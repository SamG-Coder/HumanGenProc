//! Detail projections in the registered T09 rest frame, in metres.
//! Each wrapped limb has its own island. Never interpolate across an
//! angular seam, between fingers or from an arm onto the trunk.
use glam::{Vec2, Vec3};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Region {
    Head,
    Hand(usize),
    Foot(usize),
    Trunk,
    Limb(usize),
}

impl Region {
    pub fn depth(self, p: Vec3) -> f32 {
        match self {
            Self::Head => p.x * p.x + (p.z + 0.022).powi(2),
            Self::Hand(i) if i.is_multiple_of(2) => p.z,
            Self::Hand(_) => -p.z,
            Self::Foot(_) => p.y + 0.31 * p.z,
            Self::Trunk => p.x * p.x + p.z * p.z,
            Self::Limb(i) => (p - centre(i, p.y)).length_squared(),
        }
    }
}

fn centre(i: usize, y: f32) -> Vec3 {
    let side = if i.is_multiple_of(2) { -1. } else { 1. };
    if i < 2 {
        let t = ((y - 0.83) / 0.47).clamp(0., 1.);
        Vec3::new(side * (0.245 - 0.045 * t), y, 0.016 - 0.051 * t)
    } else {
        Vec3::new(
            side * 0.089,
            y,
            -0.017 + 0.03 * ((y - 0.31) * 6.).clamp(0., 1.),
        )
    }
}

fn turn(p: Vec3) -> f32 {
    0.5 + p.x.atan2(p.z) / std::f32::consts::TAU
}

pub(super) fn body(p: Vec3, normal: Vec3, thigh: bool) -> Option<(Region, Vec2)> {
    let side = usize::from(p.x > 0.);
    let x = p.x.abs();
    // Keep padding at chart edges for the bilinear footprint.
    let panel = |id: Region, from: Vec2, size: Vec2, u: f32, v: f32| {
        let st = Vec2::new(u, v);
        if st.min_element() < 0. || st.max_element() > 1. {
            return None;
        }
        Some((id, from + 2. + (size - 4.) * st))
    };
    if p.y < 0.115 && p.z > 0.024 {
        // Incline the instep chart toward the distal ends. The back and
        // sides of the heel wrap continuously into the ankle below.
        if normal.y + 0.31 * normal.z < 0.025 {
            return None;
        }
        let u = 0.5 + (p.x - 0.097 * p.x.signum()) / 0.136;
        let v = (0.222 - p.z + 0.31 * p.y) / 0.25;
        return panel(
            Region::Foot(side),
            Vec2::new(512. * side as f32, 3328.),
            Vec2::new(512., 1280.),
            u,
            v,
        );
    }
    if p.y < 0.635 || thigh {
        let i = side + 2;
        let u = turn(p - centre(i, p.y));
        return panel(
            Region::Limb(i),
            Vec2::new(512. * side as f32, 6656.),
            Vec2::new(512., 1536.),
            u,
            (p.y + 0.02) / 0.837,
        );
    }
    if p.y < 0.85 && x > 0.181 {
        // The thumb turns away from the other nails. Wrap the chart
        // laterally here to avoid splitting the plate along its length.
        let turn = ((x - 0.289) / 0.018).clamp(0., 1.);
        let slope = turn * p.x.signum();
        let back = normal.z - slope * normal.x < 0.;
        let i = 2 * side + usize::from(back);
        let dx = p.x - 0.263 * p.x.signum() + (p.z - 0.042) * slope;
        let u = 0.5 + (if back { -dx } else { dx }) / 0.183;
        return panel(
            Region::Hand(i),
            Vec2::new(512. * (i % 2) as f32, 1280. + 1024. * side as f32),
            Vec2::new(512., 1024.),
            u,
            (p.y - 0.625) / 0.242,
        );
    }
    // Match the narrowing gap at the elbow. The deltoid turns onto the
    // trunk above the arm, so avoid a cylinder extending into the neck.
    let edge = 0.194 - 0.027 * ((p.y - 0.90) / 0.19).clamp(0., 1.)
        + 0.047 * ((p.y - 1.12) / 0.24).clamp(0., 1.);
    if x > edge && p.y < 1.36 {
        let u = turn(p - centre(side, p.y));
        return panel(
            Region::Limb(side),
            Vec2::new(512. * side as f32, 5632.),
            Vec2::new(512., 1024.),
            u,
            (p.y - 0.83) / 0.55,
        );
    }
    panel(
        Region::Trunk,
        Vec2::new(0., 4608.),
        Vec2::new(1024., 1024.),
        turn(p),
        (p.y - 0.84) / 0.746,
    )
}

#[test]
fn palms_heels_and_upper_legs_keep_separate_chart_space() {
    for (side, sign) in [-1., 1.].into_iter().enumerate() {
        for (p, n, extra, id) in [
            (
                Vec3::new(sign * 0.267, 0.73, 0.04),
                Vec3::Z,
                false,
                Region::Hand(2 * side),
            ),
            (
                Vec3::new(sign * 0.267, 0.73, 0.04),
                -Vec3::Z,
                false,
                Region::Hand(2 * side + 1),
            ),
            (
                Vec3::new(sign * 0.090, 0.02, 0.19),
                Vec3::Z,
                false,
                Region::Foot(side),
            ),
            (
                Vec3::new(sign * 0.090, 0.02, -0.044),
                -Vec3::Z,
                false,
                Region::Limb(side + 2),
            ),
            (
                Vec3::new(sign * 0.120, 0.724, 0.05),
                Vec3::Z,
                true,
                Region::Limb(side + 2),
            ),
        ] {
            let (actual, st) = body(p, n, extra).unwrap();
            assert_eq!(actual, id);
            assert!((2.0..1023.).contains(&st.x) && (1282.0..8191.).contains(&st.y));
        }
    }
}
