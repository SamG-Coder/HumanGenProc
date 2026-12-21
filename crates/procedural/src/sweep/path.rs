//! Cubic sampling by forward differences, followed by parallel transport.

use super::frame::{self, Frame};
use super::{Control, SIDES, STEPS, V, add, dot, normal, sub};
use std::array::from_fn;
use std::f32::consts::TAU;

pub(super) struct Tube {
    pub vertices: Vec<V>,
    pub cap_axes: [V; 2],
}

fn handles(path: &[Control], i: usize) -> (V, V) {
    let point = path[i];
    let p = point.position;
    let previous = if i == 0 {
        sub(p.map(|x| x * 2.), path[1].position)
    } else {
        path[i - 1].position
    };
    let next = if i + 1 == path.len() {
        sub(p.map(|x| x * 2.), previous)
    } else {
        path[i + 1].position
    };
    let (a, b) = (sub(p, previous), sub(next, p));
    let nonzero = |x: f32| if x == 0. { 1. } else { x };
    let left = nonzero(dot(a, a).sqrt());
    let right = nonzero(dot(b, b).sqrt());
    let tangent = add(a.map(|x| x / left), b.map(|x| x / right));
    // Automatic handles follow the angle bisector. Limit the influence of
    // unequal chord lengths to a factor of five at a knot.
    let divisor = nonzero(dot(tangent, tangent).sqrt() * 2.5614);
    let left = left.min(5. * right);
    let right = right.min(5. * left);
    let incoming = point
        .incoming
        .unwrap_or_else(|| sub(p, tangent.map(|x| x * (left / divisor))));
    let outgoing = point
        .outgoing
        .unwrap_or_else(|| add(p, tangent.map(|x| x * (right / divisor))));
    (incoming, outgoing)
}

fn samples(path: &[Control], handles: &[(V, V)]) -> Vec<(V, f32)> {
    let mut samples = Vec::with_capacity((path.len() - 1) * STEPS + 1);
    let n = STEPS as f32;
    for (index, knots) in path.windows(2).enumerate() {
        let a = knots[0];
        let b = knots[1];
        let mut p = a.position;
        let mut d1 = [0.; 3];
        let mut d2 = [0.; 3];
        let mut d3 = [0.; 3];
        for i in 0..3 {
            let [u, v, w, x] = [
                p[i],
                handles[index].1[i],
                handles[index + 1].0[i],
                b.position[i],
            ];
            let linear = 3. * (v - u) / n;
            let quadratic = 3. * (u - 2. * v + w) / (n * n);
            let cubic = (x - u + 3. * (v - w)) / (n * n * n);
            d1[i] = linear + quadratic + cubic;
            d2[i] = 2. * quadratic + 6. * cubic;
            d3[i] = 6. * cubic;
        }
        let mut t = 0.;
        for _ in 0..STEPS {
            samples.push((p, (1. - t) * a.radius + t * b.radius));
            p = add(p, d1);
            d1 = add(d1, d2);
            d2 = add(d2, d3);
            t += 1. / n;
        }
    }
    let end = path[path.len() - 1];
    samples.push((end.position, end.radius));
    samples
}

pub(super) fn circle(radius: f32) -> [[f32; 2]; SIDES] {
    let step = TAU / SIDES as f32;
    let mut angle = -((SIDES - 1) as f32) * step;
    from_fn(|_| {
        let (s, c) = frame::sin_cos(angle);
        angle += step;
        [c * radius, s * radius]
    })
}

pub(super) fn build(path: &[Control], profile: &[[f32; 2]; SIDES]) -> Result<Tube, String> {
    let handles: Vec<_> = (0..path.len()).map(|i| handles(path, i)).collect();
    let centers = samples(path, &handles);
    let chords: Vec<_> = centers
        .windows(2)
        .map(|p| normal(sub(p[1].0, p[0].0)))
        .collect();
    if chords.contains(&[0.; 3]) {
        return Err("A sweep contains coincident sampled points".into());
    }
    let last = centers.len() - 1;
    let mut tangents = Vec::with_capacity(centers.len());
    let endpoint = |delta: V, fallback: V| {
        let t = normal(delta);
        if t == [0.; 3] { fallback } else { t }
    };
    tangents.push(endpoint(sub(handles[0].1, centers[0].0), chords[0]));
    tangents.extend(chords.windows(2).map(|p| normal(add(p[0], p[1]))));
    tangents.push(endpoint(
        sub(centers[last].0, handles[path.len() - 1].0),
        chords[last - 1],
    ));
    if tangents.contains(&[0.; 3]) {
        return Err("A sweep has a singular tangent".into());
    }
    let frames = Frame::along(&tangents)?;
    let mut vertices = Vec::with_capacity(centers.len() * SIDES);
    for ((center, radius), frame) in centers.into_iter().zip(frames) {
        for &point in profile {
            vertices.push(add(center, frame.rotate(point).map(|x| x * radius)));
        }
    }
    Ok(Tube {
        vertices,
        cap_axes: [tangents[1].map(|x| -x), tangents[last]],
    })
}
