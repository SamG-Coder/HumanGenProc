//! Curvature-sensitive normal relaxation between the two diagonal passes.
use crate::Surface;
use glam::{DMat3, DVec3};

const BEND: f64 = 0.53;

fn normals(points: &[DVec3], faces: &[[u32; 3]]) -> Vec<DVec3> {
    let mut normals = vec![DVec3::ZERO; points.len()];
    for face in faces {
        let [a, b, c] = face.map(|i| points[i as usize]);
        let area = (b - a).cross(c - a);
        for &v in face {
            normals[v as usize] += area;
        }
    }
    for n in &mut normals {
        *n = n.normalize_or_zero();
    }
    normals
}

// Fit the symmetric 2x2 curvature tensor in the tangent plane. Give
// each neighbour an equal directional weight, regardless of distance.
fn rate(i: usize, ring: &[usize], p: &[DVec3], n: &[DVec3]) -> f64 {
    let axis = n[i].abs().min_position();
    let u = n[i]
        .cross([DVec3::X, DVec3::Y, DVec3::Z][axis])
        .normalize_or_zero();
    let v = n[i].cross(u);
    let (mut xx, mut xy, mut yy) = (0., 0., 0.);
    let mut rhs = DVec3::ZERO;
    let mut radius = 0.;
    let mut count = 0;
    for &j in ring {
        let d = p[j] - p[i];
        let dn = n[j] - n[i];
        let (x, y) = (d.dot(u), d.dot(v));
        let r = x.hypot(y);
        radius += r;
        if r <= d.length() * 1e-6 || n[j] == DVec3::ZERO {
            continue;
        }
        count += 1;
        let (x, y) = (x / r, y / r);
        let (dx, dy) = (dn.dot(u) / r, dn.dot(v) / r);
        xx += x * x;
        xy += x * y;
        yy += y * y;
        rhs += DVec3::new(x * dx, y * dx + x * dy, y * dy);
    }
    if count < 3 || xx * yy - xy * xy <= 1e-5 * (xx + yy).powi(2) {
        return 0.;
    }
    let matrix = DMat3::from_cols(
        DVec3::new(xx, xy, 0.),
        DVec3::new(xy, xx + yy, xy),
        DVec3::new(0., xy, yy),
    );
    let [a, b, c] = (matrix.inverse() * rhs).to_array();
    let curvature = 0.5 * ((a + c).abs() + (a - c).hypot(2. * b));
    let turning = curvature * (radius / f64::from(count));
    0.48 / (1. + (turning / BEND).powi(2))
}

pub(super) fn apply(mesh: &mut Surface, edges: &[[u32; 2]]) {
    let before: Vec<_> = mesh
        .vertices
        .iter()
        .map(|v| DVec3::from(v.map(f64::from)))
        .collect();
    let mut rings = vec![Vec::new(); before.len()];
    for &[a, b] in edges {
        rings[a as usize].push(b as usize);
        rings[b as usize].push(a as usize);
    }
    for (i, ring) in rings.iter_mut().enumerate() {
        ring.sort_unstable_by_key(|&j| (j < i, j));
    }

    // Keep the initial curvature mask fixed, but update the normal and
    // neighbouring weights as the surface moves. Cap total motion at 0.08 mm.
    let mut p = before.clone();
    let mut n = normals(&p, &mesh.triangles);
    let rates: Vec<_> = rings
        .iter()
        .enumerate()
        .map(|(i, r)| rate(i, r, &p, &n))
        .collect();
    for iteration in 0..2 {
        if iteration != 0 {
            n = normals(&p, &mesh.triangles);
        }
        let mut next = Vec::with_capacity(p.len());
        for (i, ring) in rings.iter().enumerate() {
            let (mut weight, mut sum) = (0., 0.);
            for &j in ring {
                let w = ((n[i].dot(n[j]).min(1.) - 1.) / (BEND * BEND)).exp();
                weight += w;
                sum += w * (p[j] - p[i]).dot(n[i]);
            }
            let step = rates[i] * sum / weight.max(1e-30);
            let offset = p[i] - before[i] + step * n[i];
            next.push(before[i] + offset * (0.08 / offset.length().max(0.08)));
        }
        p = next;
    }
    for (out, p) in mesh.vertices.iter_mut().zip(p) {
        *out = p.as_vec3().to_array();
    }
}
