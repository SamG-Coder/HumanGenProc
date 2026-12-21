//! Closest ocular surface and the contact envelope for the eyelid return.

use super::{DEPTH, RING, SAMPLES, mm};
use glam::Vec3;
use human_assembly::Mesh;

struct Face {
    a: Vec3,
    b: Vec3,
    c: Vec3,
    min: Vec3,
    max: Vec3,
}

impl Face {
    fn new([a, b, c]: [Vec3; 3]) -> Self {
        Self {
            a,
            b,
            c,
            min: a.min(b).min(c),
            max: a.max(b).max(c),
        }
    }

    // Test vertex, edge and interior Voronoi regions in that order for
    // each edge (Ericson, Real-Time Collision Detection, section 5.1.5).
    fn nearest(&self, p: Vec3) -> Vec3 {
        let ab = self.b - self.a;
        let ac = self.c - self.a;
        let d1 = ab.dot(p - self.a);
        let d2 = ac.dot(p - self.a);
        if d1 <= 0. && d2 <= 0. {
            return self.a;
        }
        let d3 = ab.dot(p - self.b);
        let d4 = ac.dot(p - self.b);
        if d3 >= 0. && d4 <= d3 {
            return self.b;
        }
        let wc = d1 * d4 - d3 * d2;
        if wc <= 0. && d1 >= 0. && d3 <= 0. {
            return self.a + ab * (d1 / (d1 - d3));
        }
        let d5 = ab.dot(p - self.c);
        let d6 = ac.dot(p - self.c);
        if d6 >= 0. && d5 <= d6 {
            return self.c;
        }
        let wb = d5 * d2 - d1 * d6;
        if wb <= 0. && d2 >= 0. && d6 <= 0. {
            return self.a + ac * (d2 / (d2 - d6));
        }
        let wa = d3 * d6 - d5 * d4;
        if wa <= 0. && d4 >= d3 && d5 >= d6 {
            let t = (d4 - d3) / (d4 - d3 + (d5 - d6));
            return self.b + (self.c - self.b) * t;
        }
        let inv = 1. / (wa + wb + wc);
        self.a + ab * (wb * inv) + ac * (wc * inv)
    }

    // Two-sided Moller-Trumbore. A positive distance is useful only up to
    // the unblurred distance to the nearest globe surface.
    fn cast(&self, origin: Vec3, direction: Vec3, limit: f32) -> Option<f32> {
        let ab = self.b - self.a;
        let ac = self.c - self.a;
        let normal = direction.cross(ac);
        let determinant = ab.dot(normal);
        if determinant == 0. {
            return None;
        }
        let inverse = determinant.recip();
        let delta = origin - self.a;
        let u = delta.dot(normal) * inverse;
        if !(0.0..=1.).contains(&u) {
            return None;
        }
        let q = delta.cross(ab);
        let v = direction.dot(q) * inverse;
        if v < 0. || u + v > 1. {
            return None;
        }
        let t = ac.dot(q) * inverse;
        (t >= 0. && t < limit).then_some(t)
    }
}

fn faces(left: bool, meshes: &[Mesh]) -> Result<(Vec<Face>, usize), String> {
    let mut faces = Vec::new();
    let mut globe = 0;
    for name in [
        "Sclera",
        "Cornea",
        "Medial rectus muscle",
        "Lateral rectus muscle",
        "Superior rectus muscle",
        "Inferior rectus muscle",
    ] {
        let full = format!("{name}.{}", if left { 'l' } else { 'r' });
        let mesh = meshes
            .iter()
            .find(|m| m.name == full)
            .ok_or_else(|| format!("Missing ocular surface {full}"))?;
        let points: Vec<_> = mesh.vertices.iter().copied().map(mm).collect();
        if mesh.triangles.is_empty() || !points.iter().all(|p| p.is_finite()) {
            return Err(format!("Invalid ocular surface {full}"));
        }
        let initial = faces.len();
        for tri in &mesh.triangles {
            if tri.iter().any(|&i| i as usize >= points.len()) {
                return Err(format!("Invalid triangle in {full}"));
            }
            // The native limbus contains coincident edges. Their zero-area
            // triangles have no surface and no well-defined barycentrics.
            let [a, b, c] = tri.map(|i| points[i as usize]);
            if (b - a).cross(c - a).length_squared() > 0. {
                faces.push(Face::new([a, b, c]));
            }
        }
        if faces.len() == initial {
            return Err(format!("Degenerate ocular surface {full}"));
        }
        if name == "Cornea" {
            globe = faces.len();
        }
    }
    Ok((faces, globe))
}

fn closest(p: Vec3, globe: &[Face]) -> Vec3 {
    let mut best = f32::INFINITY;
    let mut point = p;
    for face in globe {
        if p.distance_squared(p.clamp(face.min, face.max)) >= best {
            continue;
        }
        let q = face.nearest(p);
        let dist = p.distance_squared(q);
        if dist < best {
            point = q;
            best = dist;
        }
    }
    point
}

// Blur Attribute works on the original quad graph. The ends have three
// neighbors rather than four, and triangulation diagonals never contribute.
fn blur(ring: &[Vec3]) -> Vec<Vec3> {
    let mut src = ring.repeat(DEPTH + 1);
    let mut dst = vec![Vec3::ZERO; src.len()];
    for _ in 0..3 {
        for (i, value) in dst.iter_mut().enumerate() {
            let row = i / RING * RING;
            let mut sum = src[i] + src[row + (i + RING - 1) % RING] + src[row + (i + 1) % RING];
            let mut count = 3.;
            if i >= RING {
                sum += src[i - RING];
                count += 1.;
            }
            if i + RING < src.len() {
                sum += src[i + RING];
                count += 1.;
            }
            *value = sum * (1. / count);
        }
        std::mem::swap(&mut src, &mut dst);
    }
    src
}

pub(super) fn targets(rim: &[Vec3], left: bool, meshes: &[Mesh]) -> Result<Vec<Vec3>, String> {
    let (cover, globe) = faces(left, meshes)?;
    let nearest: Vec<_> = rim.iter().map(|&p| closest(p, &cover[..globe])).collect();
    let mut targets = blur(&nearest);
    // Cull once per original skin edge. All depths in a column share a
    // ray origin and length. A hit must lie within that column's box.
    let mut candidates = Vec::new();
    for start in (0..RING).step_by(SAMPLES) {
        let columns = start..start + SAMPLES;
        let mut lower = Vec3::INFINITY;
        let mut upper = Vec3::NEG_INFINITY;
        for i in columns.clone() {
            let radius = Vec3::splat(rim[i].distance(nearest[i]));
            lower = lower.min(rim[i] - radius);
            upper = upper.max(rim[i] + radius);
        }
        candidates.clear();
        candidates.extend(
            cover
                .iter()
                .filter(|f| f.min.cmple(upper).all() && f.max.cmpge(lower).all()),
        );
        for i in columns {
            let p = rim[i];
            let length = p.distance(nearest[i]);
            for target in targets[i..].iter_mut().step_by(RING) {
                let direction = (*target - p).normalize_or_zero();
                let mut limit = length;
                for face in &candidates {
                    if let Some(distance) = face.cast(p, direction, limit) {
                        *target = p + direction * distance;
                        limit = distance;
                    }
                }
            }
        }
    }
    Ok(targets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothing_wraps_and_obeys_quad_adjacency() {
        let mut impulse = vec![Vec3::ZERO; RING];
        impulse[0] = Vec3::X;
        let smooth = blur(&impulse);
        // Three iterations reach column three only by three horizontal hops.
        assert_eq!(smooth[3], Vec3::X / 64.);
        assert_eq!(smooth[3], smooth[RING - 3]);
        assert_eq!(smooth[3], smooth[DEPTH * RING + 3]);
        assert!((smooth[6 * RING + 3].x - 1. / 125.).abs() < 1e-7);
        assert_eq!(smooth[4], Vec3::ZERO);
    }

    #[test]
    fn nearest_point_and_two_sided_clipped_ray() {
        for points in [
            [Vec3::ZERO, Vec3::X, Vec3::Y],
            [Vec3::ZERO, Vec3::Y, Vec3::X],
        ] {
            let f = Face::new(points);
            assert_eq!(f.nearest(-Vec3::ONE), Vec3::ZERO);
            assert_eq!(f.nearest(Vec3::ONE), Vec3::new(0.5, 0.5, 0.));
            let source = Vec3::new(0.25, 0.25, 1.);
            assert_eq!(f.nearest(source), source - Vec3::Z);
            assert_eq!(f.cast(source, -Vec3::Z, 1.1), Some(1.));
            assert_eq!(f.cast(source, -Vec3::Z, 0.9), None);
            assert_eq!(f.cast(source, Vec3::Z, 1.1), None);
        }
    }
}
