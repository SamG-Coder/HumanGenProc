//! Optional scalp grooming in the T09 rest frame. The outline and style
//! parameters below are artistic choices in millimetres. Only the evaluated
//! skin triangles supply root positions. Cut zero retains the reference.
use super::{Batch, fibres};
use glam::Vec3;
use human_assembly::Mesh;
use human_procedural::scalp::Scalp as Fit;

struct Root {
    p: Vec3,
    n: Vec3,
    edge: f32,
    key: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Cut {
    Buzz,
    Crop,
    Sweep,
    Crew,
    Fade,
    Curtains,
    Slick,
    Quiff,
    Fringe,
    Curls,
    Hawk,
}

const LAYERS: usize = 40;
type Layers = [Vec<u32>; LAYERS];

/// Fixed follicles shared between cuts. No copy of the input mesh is kept.
pub(crate) struct Scalp {
    roots: Vec<Root>,
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn join(a: f32, b: f32, width: f32) -> f32 {
    let t = (width - (a - b).abs()).max(0.);
    a.max(b) + 0.25 * t * t / width
}

// Positive inside the hairline. The frontal peak recedes at the temples.
// Curve up over the helix, leaving a separate tapered strip at each sideburn.
fn margin(p: Vec3) -> f32 {
    let x = p.x.abs();
    let y = p.y;
    let z = p.z;
    let front = 1668. + 3.5 * smooth(1., 17., x) + 8. * smooth(23., 52., x) + 0.035 * p.x;
    let temple = 45. + 5. * smooth(1575., 1613., y) + 17. * smooth(1613., 1639., y)
        - 4. * smooth(1639., 1662., y)
        + 3. * smooth(1662., 1680., y);
    let behind = -14. - 18. * smooth(1610., 1550., y);
    let ear = join((z - 31.).max(behind - z), y - 1630., 18.);
    let nape =
        1549. + 22. * smooth(26., 60., x) + 9. * smooth(12., 26., z) + 4. * smooth(38., 49., z);
    let line = join(y - front, temple - z, 7.).min(ear).min(y - nape);
    line + 1.15 * (0.14 * p.x + 0.09 * z).sin() + 0.62 * (0.52 * y - 0.46 * z).sin()
}

struct Random(u32);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 * (1. / 16_777_216.)
    }

    fn signed(&mut self) -> f32 {
        2. * self.next() - 1.
    }
}

pub(crate) fn extract(skin: &Mesh, fit: Option<&Fit>) -> Result<Scalp, String> {
    if skin.layer.split_ascii_whitespace().next() != Some("T09") {
        return Err("Expected the outer skin for scalp hair".into());
    }
    let mut p = Vec::with_capacity(skin.vertices.len());
    for &v in &skin.vertices {
        let point = if v[1] >= 1.535 {
            fit.map_or(v, |f| f.map(v))
        } else {
            v
        };
        let point = Vec3::from(point) * 1000.;
        if !point.is_finite() || point.abs().max_element() >= 5000. {
            return Err("Invalid skin position".into());
        }
        p.push(point);
    }
    let mut normals = vec![Vec3::ZERO; p.len()];
    for &ids in &skin.triangles {
        let [a, b, c] = ids.map(|i| i as usize);
        if a.max(b).max(c) >= p.len() {
            return Err("Invalid skin triangle".into());
        }
        if p[a].y.max(p[b].y).max(p[c].y) < 1540. {
            continue;
        }
        let n = (p[b] - p[a]).cross(p[c] - p[a]);
        normals[a] += n;
        normals[b] += n;
        normals[c] += n;
    }
    let mut roots = Vec::with_capacity(60_000);
    let mut candidates = 0;
    for (id, &ids) in skin.triangles.iter().enumerate() {
        let [a, b, c] = ids.map(|i| i as usize);
        if p[a].y.max(p[b].y).max(p[c].y) < 1544. {
            continue;
        }
        let u = p[b] - p[a];
        let v = p[c] - p[a];
        // A local stream keeps a reshaped face from resampling the rest
        // of the head when the composition changes.
        let mut rng = Random((id as u32 + 1).wrapping_mul(0x9e37_79b9));
        // Area-weighted stochastic rounding keeps density independent of
        // the source tessellation. Stratify samples on the larger faces.
        let count = (0.5 * 0.82 * u.cross(v).length() + rng.next()) as usize;
        // Bound allocation even if a malformed triangle spans metres.
        candidates += count;
        if candidates > 205_000 {
            return Err("Unexpected scalp surface area".into());
        }
        for i in 0..count {
            let r = ((i as f32 + rng.next()) / count as f32).sqrt();
            let s = r * rng.next();
            let point = p[a] + u * (r - s) + v * s;
            let edge = margin(point);
            if edge <= -2.5 {
                continue;
            }
            let n = normals[a] * (1. - r) + normals[b] * (r - s) + normals[c] * s;
            if let Some(n) = n.try_normalize() {
                roots.push(Root {
                    p: point,
                    n,
                    edge,
                    key: rng.0,
                });
            }
        }
    }
    if roots.is_empty() {
        return Err("Missing scalp surface".into());
    }
    // A skin file can be ordered by longitude. Decorrelate adjacent
    // fragments at the same height before the alpha-blended draw.
    let mut rng = Random(0xb14e_0511);
    for i in (1..roots.len()).rev() {
        roots.swap(i, (rng.next() * (i + 1) as f32) as usize);
    }
    Ok(Scalp { roots })
}

pub(super) fn build(batch: &mut Batch, scalp: &Scalp, cut: u8, seed: u32) -> Result<(), String> {
    let (cut, points) = match cut {
        0 => return Ok(()),
        1 => (Cut::Buzz, 3),
        2 => (Cut::Crop, 6),
        3 => (Cut::Sweep, 8),
        4 => (Cut::Crew, 5),
        5 => (Cut::Fade, 5),
        6 => (Cut::Curtains, 9),
        7 => (Cut::Slick, 8),
        8 => (Cut::Quiff, 7),
        9 => (Cut::Fringe, 7),
        10 => (Cut::Curls, 9),
        11 => (Cut::Hawk, 6),
        _ => return Err("Unknown scalp haircut".into()),
    };
    let count = scalp.roots.len();
    batch.vertices.reserve(2 * points * count);
    batch.indices.reserve(6 * (points - 1) * count);
    let start = batch.vertices.len();
    let mut layers: Layers = std::array::from_fn(|_| Vec::new());
    let seed = seed.wrapping_mul(0x9e37_79b9);
    for root in &scalp.roots {
        let mut rng = Random(root.key.wrapping_add(seed).max(1));
        if rng.next() < smooth(-2.5, 3.5, root.edge) {
            grow(batch, root, cut, &mut rng, &mut layers);
        }
    }
    // Inner segments first. The depth-writing ribbons then composite
    // each successive layer over the root coverage.
    for base in layers.into_iter().flatten() {
        batch
            .indices
            .extend([base, base + 1, base + 2, base + 2, base + 1, base + 3]);
    }
    // Distinguish optional scalp fibres from measured fibres while preserving
    // the ribbon's radius, roughness, signed side and root-to-tip progression.
    for vertex in &mut batch.vertices[start..] {
        vertex[5] &= !u32::from_ne_bytes([0, 1, 0, 0]);
    }
    Ok(())
}

fn grow(batch: &mut Batch, root: &Root, cut: Cut, rng: &mut Random, layers: &mut Layers) {
    let p = root.p;
    let top = smooth(1650., 1694., p.y + 0.30 * p.z - 0.16 * p.x.abs())
        * (1. - smooth(52., 79., p.x.abs()));
    let fade = smooth(1602., 1672., p.y - 0.60 * p.z.min(0.));
    let edge = smooth(-2., 11., root.edge);
    let temple = smooth(21., 32., p.z) * smooth(58., 41., p.z) * smooth(1642., 1598., p.y);
    let side = Vec3::new(
        0.15 * p.x.signum(),
        -1.,
        -0.32 + 0.37 * smooth(14., 40., p.z),
    );
    // Neighbouring roots follow the same locks. Break up the lock widths,
    // their turn and their lift with a second, smaller scale.
    let curl = (p.z * 0.13 + p.x * 0.07 + p.y * 0.11).sin();
    let lock = (p.x * 0.39 + 1.25 * curl + p.y * 0.18 + 0.78 * (0.20 * p.x).sin()).sin();
    let wave = (p.z * 0.22 + p.x * 0.12 + p.y * 0.08 + lock * 0.47).sin();
    let grain = 0.6 * lock + 0.4 * wave;
    let fringe = smooth(35., 92., p.z);
    let (span, lift, comb) = match cut {
        Cut::Buzz => (
            1.3 + 3.2 * fade + 2.8 * top + 0.85 * temple,
            0.50,
            Vec3::new(0.21, -0.36, 1.),
        ),
        Cut::Crop => (
            2.8 + 8.5 * fade + 2.2 * temple + top * (19. + 8. * fringe),
            0.26 + 0.08 * grain,
            Vec3::new(
                0.25 + 0.28 * lock
                    + 0.18 * curl
                    + 0.15 * smooth(27., 60., p.x.abs()) * p.x.signum(),
                -0.32,
                1.,
            ),
        ),
        Cut::Sweep => {
            let part = smooth(-43., -37., p.x - 0.06 * p.z + 0.8 * curl);
            (
                3.8 + 13. * fade + 3.6 * temple + top * (18. + part * (17. + 15. * fringe)),
                0.245 + 0.055 * fringe + 0.037 * wave,
                Vec3::new(2. * part - 1., 0.69 * fringe, -0.26 + 0.20 * wave),
            )
        }
        Cut::Crew => (
            1.5 + 4. * fade + top * (7. + 12. * fringe),
            0.79 + 0.06 * wave,
            Vec3::new(0.1 * lock, 0.4, 1.),
        ),
        Cut::Fade => {
            let blend = smooth(1630., 1695., p.y - 0.34 * p.z.min(0.));
            (
                1. + 4. * blend + top * (14. + 7. * grain),
                0.48 + 0.13 * lock,
                Vec3::new(-0.58 + 0.44 * wave, 0., 1.),
            )
        }
        Cut::Curtains => {
            let split = 2. * smooth(-2., 2., p.x + 0.95 * curl) - 1.;
            (
                6. + 20. * fade + top * (22. + 18. * fringe),
                0.22 + 0.13 * fringe + 0.04 * grain,
                Vec3::new(split, -0.35, 0.38 + 0.14 * wave),
            )
        }
        Cut::Slick => (
            4. + 12. * fade + top * (30. + 15. * fringe),
            0.18 + 0.04 * wave,
            Vec3::new(-0.008 * p.x, 0.7 * fringe, -1.),
        ),
        Cut::Quiff => (
            2. + 7. * fade + top * (21. + 32. * fringe),
            0.33 + 0.29 * fringe + 0.05 * grain,
            Vec3::new(-0.48, 0.9 * fringe, -1.),
        ),
        Cut::Fringe => (
            2. + 7. * fade + top * (29. + 23. * fringe),
            0.19 + 0.04 * wave,
            Vec3::new(0.08 * curl + 0.11 * lock, -0.82, 1.),
        ),
        Cut::Curls => (
            3. + 12. * fade + top * (13. + 6. * grain),
            0.45 + 0.06 * wave,
            Vec3::new(0.6 * lock, -0.26, 1.),
        ),
        Cut::Hawk => {
            let crest = 1. - smooth(6., 37., p.x.abs() + 2. * grain);
            (
                1.5 + 3. * fade + top * (6. + 30. * crest),
                0.54 + 0.32 * crest,
                Vec3::new(-p.x * 0.062, 0.45, -0.6),
            )
        }
    };
    let span = span * (0.47 + 0.53 * edge) * (1. + 0.10 * grain + 0.105 * rng.signed());
    let lift = lift * (0.87 + 0.13 * rng.signed());
    let flow = side.lerp(comb, top);
    let n = root.n;
    let d = (flow - n * n.dot(flow))
        .try_normalize()
        .unwrap_or_else(|| n.any_orthonormal_vector());
    let d = (d + n.cross(d) * (0.22 * grain + 0.14 * rng.signed())).normalize_or_zero();
    let lateral = n.cross(d);
    let radius = (if cut == Cut::Buzz { 0.000125 } else { 0.000093 })
        * (0.67 + 0.33 * edge)
        * (1. + 0.21 * rng.signed());
    let count = if cut == Cut::Buzz || span < 8.5 {
        3
    } else if cut == Cut::Curls {
        if span < 20. { 7 } else { 10 }
    } else if span < 18. {
        5
    } else if span < 40. {
        7
    } else {
        10
    };
    let mut points = [[0.; 3]; 10];
    let mut radii = [0.; 10];
    let bend = 0.07 * wave + 0.025 * rng.signed();
    let (trail, taper) = if cut == Cut::Buzz {
        (0.77, 0.40)
    } else {
        (0.44, 0.76)
    };
    let mut previous_height = 0.;
    for i in 0..count {
        let t = i as f32 / (count - 1) as f32;
        let arch = t * (1. - t);
        // Lock-coherent coils in the lateral/normal plane. A smooth
        // envelope at the root preserves the initial emergence direction.
        let (twist, rise) = if cut == Cut::Curls {
            let phase = (5.2 + 2.6 * smooth(12., 24., span) + 1.3 * wave) * t + 2. * curl;
            let amplitude = 0.21 * span * smooth(0., 0.42, t);
            let (sin, cos) = phase.sin_cos();
            (sin * amplitude, (1. - cos) * amplitude)
        } else {
            (0., 0.)
        };
        let height = span * lift * (3.2 * arch + trail * t) + rise;
        if i > 0 {
            let layer = ((height + previous_height) * 1.5) as usize;
            layers[layer.min(LAYERS - 1)].push((batch.vertices.len() + 2 * (i - 1)) as u32);
        }
        previous_height = height;
        let reach = span * t * (1. - 0.3 * lift);
        // Second-order curvature around a nominal 94 mm cranial radius.
        // Both the bend and fall vanish at the skin.
        let fall = reach * reach * 0.0053;
        let turn = twist + span * bend * (4. * arch * (2. * t - 1.) + 0.3 * t);
        points[i] = ((p + d * reach + n * (height - fall) + lateral * turn) * 0.001).to_array();
        radii[i] = radius * (1. - 0.16 * t - taper * t.powi(4));
    }
    fibres::strand(
        batch,
        &points[..count],
        &radii[..count],
        0.62 + 0.04 * grain,
        rng.0,
        false,
    );
}

#[cfg(test)]
mod tests;
