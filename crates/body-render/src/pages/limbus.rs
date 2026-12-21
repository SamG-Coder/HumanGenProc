//! Rebuild the T12 opacity field before the bulbar shell was fitted to the eye.
//! The source casts rays into the native sclera and fades over one median
//! edge length. Distances on the fitted shell lose most of the first step.
//! The baker compares the result with the pinned Blender point attribute
//! before page splitting to correct rounding after the world-space import.

use glam::DVec3;
use human_assembly::{Assembly, Mesh};
use std::f64::consts::FRAC_PI_2;

const RIM: usize = 32;
const SUBDIVISIONS: usize = 8;
const COLUMNS: usize = RIM * SUBDIVISIONS;
const RINGS: usize = 49;
const OPACITY: f64 = 0.55;

struct Eye {
    name: &'static str,
    offset: [f64; 3],
    step: f64,
}

// Axis offset from the imported box centre and median native edge length in mm.
// tools/assembly/audit_limbus.py measures the offset after the f32 metre round trip.
// The local axes agree with Blender's world axes to within 5e-12.
const EYES: [Eye; 2] = [
    Eye {
        name: "Sclera.l",
        offset: [0.5013828277587891, -0.9983062744140625, 0.07427978515625],
        step: 2.094821216270466,
    },
    Eye {
        name: "Sclera.r",
        offset: [-0.5031566619873047, -1.0002288818359375, 0.074951171875],
        step: 2.0953440211949568,
    },
];

// The 32 open edges of the native triangular shell form the limbus.
// Sorting around the local optical axis recovers the T12 source order.
fn boundary(points: &[DVec3], triangles: &[[u32; 3]]) -> Result<Vec<usize>, String> {
    let mut edges = Vec::with_capacity(triangles.len() * 3);
    for &[i, j, k] in triangles {
        if i.max(j).max(k) as usize >= points.len() || i == j || j == k || k == i {
            return Err("Invalid scleral triangle".into());
        }
        for (a, b) in [(i, j), (j, k), (k, i)] {
            edges.push((a.min(b) as usize, a.max(b) as usize));
        }
    }
    edges.sort_unstable();
    let mut rim = Vec::with_capacity(RIM * 2);
    for incident in edges.chunk_by(|a, b| a == b) {
        match incident {
            &[(a, b)] => rim.extend([a, b]),
            [_, _] => {}
            _ => return Err("Non-manifold scleral edge".into()),
        }
    }
    rim.sort_unstable();
    if rim.len() != 2 * RIM || rim.chunk_by(|a, b| a == b).any(|v| v.len() != 2) {
        return Err("Invalid scleral rim".into());
    }
    rim.dedup();
    let angle = |id: usize| points[id].z.atan2(points[id].x);
    rim.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
    Ok(rim)
}

type Triangle = [DVec3; 3];

// The source ray starts at radius 25 mm and travels 24 mm inward.
// Intersect from the origin and choose the outermost hit on that segment.
fn radius([a, b, c]: Triangle, direction: DVec3) -> Option<f64> {
    let ab = b - a;
    let ac = c - a;
    let h = direction.cross(ac);
    let det = ab.dot(h);
    if det.abs() < 1e-15 {
        return None;
    }
    // Include both adjacent faces on a shared edge.
    const EPS: f64 = 1e-10;
    let u = (-a).dot(h) / det;
    if !(-EPS..=1. + EPS).contains(&u) {
        return None;
    }
    let q = (-a).cross(ab);
    let v = direction.dot(q) / det;
    if v < -EPS || u + v > 1. + EPS {
        return None;
    }
    let r = ac.dot(q) / det;
    (1.0..=25.).contains(&r).then_some(r)
}

fn opacity(f: f64) -> u8 {
    // The mix node stores transparency in a single-precision attribute.
    let transparency = (1.0 - OPACITY * f * f * (3.0 - 2.0 * f)) as f32;
    ((1.0 - f64::from(transparency)) * 255.0).round() as u8
}

fn sample(mesh: &Mesh, eye: &Eye, out: &mut [u8]) -> Result<(), String> {
    if mesh.vertices.len() != 577 || mesh.triangles.len() != 1120 {
        return Err(format!("Unexpected geometry for {}", eye.name));
    }
    let mut points: Vec<_> = mesh
        .vertices
        .iter()
        .map(|&[x, y, z]| {
            // Undo the metre conversion in the original f32 world frame.
            let mm = [x, -z, y].map(|a| f64::from(a * 1000.0));
            DVec3::from(mm)
        })
        .collect();
    if points.iter().any(|v| !v.is_finite()) {
        return Err("Non-finite scleral geometry".into());
    }
    let lo = points.iter().copied().reduce(DVec3::min).unwrap();
    let hi = points.iter().copied().reduce(DVec3::max).unwrap();
    let origin = (lo + hi) * 0.5 + DVec3::from(eye.offset);
    for point in &mut points {
        *point -= origin;
    }
    let rim = boundary(&points, &mesh.triangles)?;
    let triangles: Vec<_> = mesh
        .triangles
        .iter()
        .map(|t| t.map(|i| points[i as usize]))
        .collect();
    let mut candidates = Vec::new();
    out.fill(opacity(1.0));
    out[..COLUMNS].fill(0);
    for i in 0..COLUMNS {
        let edge = i / SUBDIVISIONS;
        let a = points[rim[edge]];
        let b = points[rim[(edge + 1) % RIM]];
        let start = a + (b - a) * ((i % SUBDIVISIONS) as f64 / SUBDIVISIONS as f64);
        let angle = (-start.y / start.length()).acos();
        let radial = DVec3::new(start.x, 0., start.z)
            .try_normalize()
            .ok_or("Degenerate scleral rim")?;
        // All rays in a column lie in the same plane through the centre.
        // Cull whole faces once per column before measuring the arc.
        let plane = radial.cross(DVec3::Y);
        candidates.clear();
        for &triangle in &triangles {
            let [u, v, w] = triangle.map(|p| plane.dot(p));
            if u.max(v).max(w) >= -1e-10 && u.min(v).min(w) <= 1e-10 {
                candidates.push(triangle);
            }
        }
        let mut previous = start;
        let mut distance = 0.;
        for j in 1..RINGS {
            let theta = angle + (FRAC_PI_2 - angle) * j as f64 / (RINGS - 1) as f64;
            let (sin, cos) = theta.sin_cos();
            let direction = radial * sin - DVec3::Y * cos;
            let r = candidates
                .iter()
                .filter_map(|&t| radius(t, direction))
                .reduce(f64::max)
                .ok_or_else(|| format!("No {} intersection at ring {j}, column {i}", eye.name))?;
            let point = direction * r;
            distance += previous.distance(point);
            previous = point;
            // Cumulative length only increases, so all subsequent rings
            // keep the maximum opacity set before the traversal.
            if distance >= eye.step {
                break;
            }
            out[j * COLUMNS + i] = opacity(distance / eye.step);
        }
    }
    Ok(())
}

/// Evaluate both eyes in T12 manifest order, before GPU corner remapping.
pub(super) fn predict(body: &Assembly) -> Result<Vec<u8>, String> {
    let mut result = vec![0; EYES.len() * COLUMNS * RINGS];
    for (eye, dst) in EYES.iter().zip(result.chunks_exact_mut(COLUMNS * RINGS)) {
        let mesh = body
            .meshes
            .iter()
            .find(|m| m.name == eye.name)
            .ok_or_else(|| format!("Missing {}", eye.name))?;
        sample(mesh, eye, dst)?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radial_hit_accepts_both_windings_and_clips_to_source_segment() {
        let triangle = |y: f64| {
            [
                DVec3::new(-1., y, 0.),
                DVec3::new(1., y, 0.),
                DVec3::new(0., y, 1.),
            ]
        };
        let [a, b, c] = triangle(-11.);
        assert_eq!(radius([a, b, c], DVec3::NEG_Y), Some(11.));
        assert_eq!(radius([b, a, c], DVec3::NEG_Y), Some(11.));
        assert_eq!(radius(triangle(-0.99), DVec3::NEG_Y), None);
        assert_eq!(radius(triangle(-26.), DVec3::NEG_Y), None);
        assert_eq!(radius([a, b, c], DVec3::Y), None);
        assert_eq!(radius([a, b, c], DVec3::X), None);
    }

    #[test]
    fn native_rim_order_survives_face_permutation() {
        let mut points: Vec<_> = (0..RIM)
            .map(|i| {
                let theta = std::f64::consts::TAU * ((i as f64 + 0.5) / RIM as f64 - 0.5);
                DVec3::new(theta.cos(), 0., theta.sin())
            })
            .collect();
        points.push(DVec3::Y);
        let mut fan: Vec<_> = (0..RIM as u32)
            .rev()
            .map(|i| [i, (i + 1) % RIM as u32, RIM as u32])
            .collect();
        assert_eq!(
            boundary(&points, &fan).unwrap(),
            (0..RIM).collect::<Vec<_>>()
        );
        fan.push(fan[0]);
        assert!(boundary(&points, &fan).is_err());
        assert!(boundary(&points, &[[0, 1, u32::MAX]]).is_err());
    }

    #[test]
    fn transition_follows_the_measured_fade() {
        assert_eq!([0., 0.5, 1.].map(opacity), [0, 70, 140]);
        let samples: Vec<_> = (0..=256).map(|i| opacity(f64::from(i) / 256.)).collect();
        assert!(samples.windows(2).all(|p| p[0] <= p[1]));
    }
}
