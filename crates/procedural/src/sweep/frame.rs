//! Rotation-minimizing frames with scalar-first unit quaternions.
//! Explicit f32 expression order preserves the phase of long tube sweeps.

use super::{V, add, cross, dot, normal, sub};
use std::f64::consts::{FRAC_2_PI, FRAC_PI_2, PI, SQRT_2};

type Quaternion = [f32; 4];

// One quadrant suffices for the bounded angles used here. Evaluating these
// Taylor series in f64 before rounding to f32 avoids platform-dependent
// sinf/cosf differences. The small-angle branch retains the cubic term.
pub(super) fn sin_cos(angle: f32) -> (f32, f32) {
    let a = f64::from(angle);
    let k = (a * FRAC_2_PI).round();
    let x = a - k * FRAC_PI_2;
    let t = x * x;
    let (s, c) = if a.abs() < 1. / 128. {
        (x - x * t / 6., 1. - t / 2.)
    } else {
        let sine = x + x * t * (-1. / 6. + t * (1. / 120. + t * (-1. / 5040. + t / 362880.)));
        let cosine = 1.
            + t * (-1. / 2. + t * (1. / 24. + t * (-1. / 720. + t * (1. / 40320. - t / 3628800.))));
        (sine, cosine)
    };
    let (s, c) = (s as f32, c as f32);
    match (k as i32).rem_euclid(4) {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

fn product([e, f, g, h]: Quaternion, [x, y, z, w]: Quaternion) -> Quaternion {
    [
        e * x - f * y - g * z - h * w,
        e * y + f * x + g * w - h * z,
        e * z + g * x + h * y - f * w,
        e * w + h * x + f * z - g * y,
    ]
}

fn axis_angle(axis: V, half: f32) -> Quaternion {
    let [x, y, z] = normal(axis);
    let (s, c) = sin_cos(half);
    [c, x * s, y * s, z * s]
}

fn initial(tangent: V) -> Quaternion {
    // Rotate local +Z onto the first tangent, then set the azimuth about it.
    // A vertical path needs an explicit fallback axis.
    let [x, y, z] = tangent;
    let length = dot(tangent, tangent).sqrt();
    let axis = [if x.abs() + y.abs() < 1e-4 { 1. } else { -y }, x, 0.];
    let cos_theta = (z / length).clamp(-1., 1.);
    let theta = if cos_theta < -0.5 {
        let half_chord = ((1. + cos_theta) * 0.5).sqrt();
        (PI - 2. * f64::from(half_chord).asin()) as f32
    } else {
        f64::from(cos_theta).acos() as f32
    };
    let tilt = axis_angle(axis, 0.5 * theta);
    let [a, b, c, d] = tilt.map(|v| f64::from(v) * SQRT_2);
    let ax = (a * c + b * d) as f32;
    let ay = (-a * b + c * d) as f32;
    let roll = -0.5 * (f64::from(-ax).atan2(f64::from(-ay)) as f32);
    let (s, c) = sin_cos(roll);
    let scale = s / length;
    product([c, x * scale, y * scale, z * scale], tilt)
}

fn transport(q: Quaternion, a: V, b: V) -> Result<Quaternion, String> {
    // Recover the angle from the shorter chord. This remains accurate when
    // the bend is so small that the dot product rounds to one.
    let obtuse = dot(a, b) < 0.;
    let chord = if obtuse { add(a, b) } else { sub(a, b) };
    let half_length = (0.5 * dot(chord, chord).sqrt()).min(1.);
    let acute = 2. * (f64::from(half_length).asin() as f32);
    let angle = if obtuse {
        std::f32::consts::PI - acute
    } else {
        acute
    };
    let axis = cross(a, b);
    if dot(axis, axis) <= 1e-35 {
        return if obtuse {
            Err("A sweep cannot reverse its tangent in a single sample".into())
        } else {
            Ok(q)
        };
    }
    Ok(product(axis_angle(axis, 0.5 * angle), q))
}

pub(super) struct Frame(Quaternion);

impl Frame {
    // Each transport operates on the unrounded chain before the final
    // normalization. Correct the first frame by transporting back from the
    // second so that the endpoint uses exactly the same phase convention.
    pub(super) fn along(tangents: &[V]) -> Result<Vec<Self>, String> {
        let mut q = initial(tangents[0]);
        let mut frames = Vec::with_capacity(tangents.len());
        frames.push(Self(q));
        for ab in tangents.windows(2) {
            q = transport(q, ab[0], ab[1])?;
            frames.push(Self(q));
        }
        frames[0] = Self(transport(frames[1].0, tangents[1], tangents[0])?);
        for Self(q) in &mut frames {
            let [w, x, y, z] = *q;
            let factor = 1. / (w * w + x * x + y * y + z * z).sqrt();
            *q = q.map(|v| v * factor);
        }
        Ok(frames)
    }

    pub(super) fn rotate(&self, [x, y]: [f32; 2]) -> V {
        // Rotate a point in the local XY plane by q * point * conjugate(q).
        let [a, b, c, d] = self.0;
        let e = -b * x - c * y;
        let f = a * x - d * y;
        let g = a * y + d * x;
        let h = b * y - c * x;
        [
            e * (-b) + f * a - g * d + h * c,
            e * (-c) + g * a - h * b + f * d,
            e * (-d) + h * a - f * c + g * b,
        ]
    }
}
