//! Fair the inner return of the registered T11 lower lid. The nearest
//! globe triangle switches at the cornea, leaving a small double dip in
//! the contact line. Work on a render copy, never on a captured state.
use human_assembly::Mesh;

const RING: usize = 42 * 6;
const DEPTH: usize = 12;
type Point = [f32; 3];

pub(in crate::pages) fn fitted(mesh: &Mesh) -> Option<Vec<Point>> {
    if !mesh.layer.starts_with("T11 ")
        || mesh.vertices.len() != (DEPTH + 1) * RING
        || mesh.triangles.len() != 2 * DEPTH * RING
        || mesh.materials.first()?.as_deref()? != "Mucosa | illustrative tint"
    {
        return None;
    }
    fair(&mesh.vertices)
}

// Local linear regression, weighted by the interval each sample covers.
// The spacing changes across the 42 original edges. Equal weights would
// pull the contour towards the closely spaced samples near the corners.
fn correction(inner: &[Point], point: Point, mid: f32, radius: f32) -> f32 {
    let mut sum = 0.;
    let mut sx = 0.;
    let mut sy = 0.;
    let mut sxx = 0.;
    let mut sxy = 0.;
    for (i, q) in inner.iter().enumerate() {
        let x = (q[0] - point[0]) / radius;
        if q[1] >= mid || x.abs() >= 1. {
            continue;
        }
        let left = inner[(i + RING - 1) % RING][0];
        let right = inner[(i + 1) % RING][0];
        let w = (right - left).abs() / radius * (1. - x * x).powi(3);
        let y = q[1] - point[1];
        sum += w;
        sx += w * x;
        sy += w * y;
        sxx += w * x * x;
        sxy += w * x * y;
    }
    let det = sum * sxx - sx * sx;
    if det > 1.0e-6 {
        (sy * sxx - sx * sxy) / det
    } else {
        0.
    }
}

fn fair(source: &[Point]) -> Option<Vec<Point>> {
    let margin = &source[..RING];
    let inner = &source[DEPTH * RING..];
    let bounds = |axis: usize| {
        margin
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p[axis]), hi.max(p[axis]))
            })
    };
    let (left, right) = bounds(0);
    let (bottom, top) = bounds(1);
    let width = right - left;
    if width <= 0. || top <= bottom {
        return None;
    }
    let mid = (bottom + top) * 0.5;
    let mut fitted = source.to_vec();
    for (i, &p) in inner.iter().enumerate() {
        let u = ((p[0] - (left + right) * 0.5) / width).abs();
        if p[1] >= mid || margin[i][1] >= mid || u >= 0.31 {
            continue;
        }
        let t = ((0.31 - u) / 0.13).min(1.);
        let falloff = t * t * (3. - 2. * t);
        let cap = width * 0.022;
        let dy = correction(inner, p, mid, width * 0.19).clamp(-cap, cap) * falloff;
        // The first row is the shared T09 skin seam. Leave every point
        // on that row fixed and interpolate down each existing column.
        for j in 1..=DEPTH {
            fitted[j * RING + i][1] += dy * (j as f32 / DEPTH as f32);
        }
    }
    Some(fitted)
}
