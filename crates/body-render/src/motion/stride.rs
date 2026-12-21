//! Ground-constrained walk. The two feet advance by one shared stride. Remove
//! that travel after placement so the camera can remain still.

use super::*;

const STRIDE: f32 = 1.260;
const TOE_OFF: f32 = 0.62;

// Shape-preserving cubic interpolation. Flat intervals have zero velocity
// at both ends, including the portions outside a curve's active interval.
fn curve(t: f32, keys: &[(f32, f32)]) -> f32 {
    let i = keys.partition_point(|&(x, _)| x <= t);
    if i == 0 {
        return keys[0].1;
    }
    if i == keys.len() {
        return keys[i - 1].1;
    }
    let tangent = |j: usize| {
        if j == 0 || j + 1 == keys.len() {
            return 0.;
        }
        let (x, y) = keys[j];
        let a = x - keys[j - 1].0;
        let b = keys[j + 1].0 - x;
        let u = (y - keys[j - 1].1) / a;
        let v = (keys[j + 1].1 - y) / b;
        if u * v <= 0. {
            0.
        } else {
            3. * (a + b) / ((a + 2. * b) / u + (2. * a + b) / v)
        }
    };
    let (x, y) = keys[i - 1];
    let width = keys[i].0 - x;
    let u = (t - x) / width;
    y + (keys[i].1 - y) * u * u * (3. - 2. * u)
        + width * u * (1. - u) * ((1. - u) * tangent(i - 1) - u * tangent(i))
}

struct Step {
    ankle: Vec3,
    foot: Quat,
    toes: Quat,
}

fn toe_joint(side: &Side) -> Vec3 {
    // Mean sagittal hinge across the central metatarsal heads.
    Vec3::new(side.ankle.x, 0.013, 0.132)
}

fn step(side: &Side, p: f32) -> Step {
    // Start these curves in flat stance. This keeps the first derivative
    // continuous across heel strike, which falls inside their last segment.
    let t = if p < 0.15 { p + 1. } else { p };
    let angle = curve(
        t,
        &[
            (0.38, 1.2),
            (0.45, 3.2),
            (0.50, 7.5),
            (0.55, 18.),
            (0.60, 40.),
            (0.65, 60.),
            (0.675, 63.),
            (0.73, 54.),
            (0.80, 32.),
            (0.875, 1.2),
            (0.925, -17.),
            (0.965, -24.),
            (1., -21.),
            (1.05, -10.),
            (1.10, -1.7),
            (1.15, 1.2),
        ],
    );
    let curl = curve(
        p,
        &[
            (0.38, 0.),
            (0.45, 2.),
            (0.50, 6.3),
            (0.55, 16.8),
            (0.575, 24.8),
            (0.60, 27.),
            (0.625, 20.),
            (0.65, 8.),
            (0.70, 1.),
            (0.80, 0.),
        ],
    );
    // Ankle centres in mm. Corrected against the low points of the rolling
    // skin envelope at the model's -12.348 mm support plane. The ankle rises
    // well before the toes release at the end of double support.
    let height = curve(
        t,
        &[
            (0.38, 57.8),
            (0.42, 59.35),
            (0.45, 62.1),
            (0.50, 71.8),
            (0.55, 93.8),
            (0.575, 112.55),
            (0.60, 137.6),
            (0.625, 169.2),
            (0.65, 205.),
            (0.675, 226.),
            (0.71, 236.),
            (0.75, 221.),
            (0.80, 166.),
            (0.85, 107.),
            (0.885, 85.),
            (0.934, 84.),
            (0.975, 76.),
            (1., 68.1),
            (1.02, 66.0),
            (1.05, 62.35),
            (1.10, 58.7),
            (1.15, 57.8),
        ],
    );
    let s = side.sign;
    let progression = yaw(5. * s);
    let sole = pitch(1.2);
    let foot = pitch(angle);
    let toes = pitch(angle - curl);
    // Roll around a fixed heel, then transfer load through the forefoot
    // and finally the toe pad. Yaw rotates the displacement as well.
    let ankle = side.ankle;
    let heel = Vec3::new(ankle.x, -0.010, -0.039);
    let pad = Vec3::new(ankle.x, -0.0045, 0.181);
    let hinge = toe_joint(side);
    let from_heel = foot * (ankle - heel) - sole * (ankle - heel);
    let from_pad = foot * (ankle - hinge) + toes * (hinge - pad) - sole * (ankle - pad);
    let roll_off = smooth(0.16, 0.24, p) * (1. - smooth(0.84, 0.9, p));
    let rock = progression * from_heel.lerp(from_pad, roll_off);
    let forward = STRIDE * (smooth(TOE_OFF, 1., p) - p);
    // Small fore-aft correction in swing. Ease into extension before
    // contact instead of pulling the knee straight on the landing frame.
    let swing = curve(
        p,
        &[
            (0.67, 0.),
            (0.75, -15.),
            (0.80, -24.),
            (0.85, -5.5),
            (0.89, 16.8),
            (0.93, 14.2),
            (0.96, 4.),
            (0.98, 1.4),
            (1., 0.),
        ],
    );
    let out = smooth(0.625, 0.70, p) * (1. - smooth(0.72, 0.98, p));
    let ankle =
        mm(s * (63. + 13. * out), height, 333. + swing) + Vec3::new(rock.x, 0., forward + rock.z);
    Step {
        ankle,
        foot: progression * foot,
        toes: progression * toes,
    }
}

// Two-link inverse kinematics, by intersecting the thigh and shin
// spheres. The forward pole selects the bent knee ahead of the leg.
fn leg(rig: &mut Skeleton, side: &Side, target: Step, outward: f32) {
    let i = side.base;
    let hip = rig[0].apply(side.hip);
    let upper = side.knee - side.hip;
    let lower = side.ankle - side.knee;
    let line = target.ankle - hip;
    let d = line.length();
    let along = line / d;
    let forward = yaw(side.sign * outward);
    let pole = (forward * Vec3::Z)
        .reject_from_normalized(along)
        .normalize();
    let length = (upper.length_squared() - lower.length_squared() + d * d) / (2. * d);
    let offset = (upper.length_squared() - length * length).max(0.).sqrt();
    let knee = hip + along * length + pole * offset;
    let aim = |rest: Vec3, posed: Vec3, twist: Quat| {
        Quat::from_rotation_arc(twist * rest.normalize(), posed.normalize()) * twist
    };
    rig[i] = Bone::bind(side.hip, hip, aim(upper, knee - hip, forward));
    let sin_bend = offset * d / (upper.length() * lower.length());
    let shank = yaw(side.sign * (outward - 12. * sin_bend));
    rig[i + 1] = Bone::bind(side.knee, knee, aim(lower, target.ankle - knee, shank));
    rig[i + 2] = Bone::bind(side.ankle, target.ankle, target.foot);
    rig[i + 3] = rig[i + 2].joint(toe_joint(side), target.toes);
}

pub(super) fn sample(phase: f32) -> Palette {
    let (s, c) = (TAU * phase).sin_cos();
    let (s2, c2) = (2. * s * c, c * c - s * s);
    let (s3, c3) = (s2 * c + c2 * s, c2 * c - s2 * s);
    let mut rig = [Bone::REST; ROWS / 2];
    // Fit vertical travel at step frequency subject to both ankle reach
    // limits. The higher harmonics round off the transfer between feet.
    let (s4, c4) = (2. * s2 * c2, c2 * c2 - s2 * s2);
    let (s6, c6) = (2. * s3 * c3, c3 * c3 - s3 * s3);
    let height = -24.30 - 17.87 * c2 - 8.03 * s2 - 1.87 * c4 - 0.44 * s4 + 0.06 * c6 - 0.35 * s6;
    let shift = mm(
        -22.2 * c + 23.1 * s - 2.2 * c3 - 1.5 * s3,
        height,
        -1.5 * c2 + 6. * s2,
    );
    let orientation = yaw(-2.86 * c - 2.34 * s + 0.63 * c3 - 0.35 * s3)
        * roll(-2.39 * c + 0.76 * s - 1.51 * c3)
        * pitch(3.47 - 0.51 * c - 0.26 * s + 0.66 * c2);
    rig[0] = Bone::bind(PELVIS, PELVIS + shift, orientation);
    let left = step(&LEFT, phase);
    let right = step(&RIGHT, cycle(phase + 0.5));
    leg(&mut rig, &LEFT, left, 7.5 + 3.3 * c - 3.1 * s);
    leg(&mut rig, &RIGHT, right, 7.5 - 3.3 * c + 3.1 * s);

    // The shoulder line counter-rotates relative to the pelvis. The head
    // is stabilized in world orientation rather than riding the chest.
    let chest = yaw(-0.54 + 3.18 * c - 2.87 * s - 0.45 * c2 - 0.22 * s2 + 0.22 * c3 + 0.57 * s3)
        * roll(-1.32 - 2.45 * c - 3.27 * s - 0.30 * c2 + 0.54 * c3 - 0.58 * s3)
        * pitch(6.5 - 0.36 * c + 0.78 * c2 - 0.8 * s2);
    let head = yaw(1.41 * c - 1.63 * s + 0.31 * c3 - 0.16 * s3)
        * roll(-1.24 * c - 0.86 * s + 0.19 * s2 + 0.26 * s3)
        * pitch(1. + 0.64 * c2 + 0.75 * s2);
    torso(&mut rig, chest, head, Vec3::ZERO);
    arm(
        &mut rig,
        &LEFT,
        Arm {
            raise: 2.9 - 8.77 * c + 4.36 * s - 0.89 * c2 - 0.54 * s2,
            // Add 0.8 degrees to leave room for the fitted shorts.
            open: 1.65 + 1.28 * c + 0.36 * s + 0.5 * c2 + 0.45 * s2 + 0.3 * s3,
            twist: -3.74 + 5.43 * c + 0.43 * s - 2.24 * c2 + 1.75 * s2 - 0.72 * c3 - 0.43 * s3,
            bend: 22.82 - 5.7 * c + 1.18 * s + 7.57 * c2 - 5.72 * s2 - 1.19 * c3 + 1.04 * s3,
            pronate: 72. - 0.43 * c + 0.26 * c2 - 0.25 * s2 + 0.49 * c3,
        },
    );
    arm(
        &mut rig,
        &RIGHT,
        Arm {
            raise: 2.5 + 8.04 * c - 3.77 * s + 0.35 * c2 - 0.59 * s2,
            open: 0.68 - 0.67 * s - 0.25 * c2 + 0.14 * c3 - 0.22 * s3,
            twist: 10.78 - 7.37 * c + 0.96 * s - 3.17 * c2 + 1.7 * s2,
            bend: 26.57 + 5.07 * c - 3. * s + 4.57 * c2 - 2.89 * s2 + 0.30 * c3 - 0.45 * s3,
            pronate: 72. + 0.45 * c + 0.4 * s + 0.68 * c2 + 0.67 * s2,
        },
    );
    pack(rig)
}
