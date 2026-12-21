//! Register the scalp to the rigid cranium on a display copy. The original
//! whole-body fit constrains the bounds centres of the two skulls, leaving
//! substantial differences in their anterior and posterior radii.
//!
//! All soft layers sample one continuous field in the same rest frame.
//! The fit is relative to the two epicranial sheets. It does not require
//! corresponding vertex ids, source atlas coordinates or a stored head.
use glam::Vec3;
use human_assembly::Mesh;

const N: usize = 31;
const SIZE: usize = N * N;
const PITCH: f32 = 0.09;
const MID: f32 = (N / 2) as f32;

// The frontal cap and occiput share a seam-free stereographic chart.
// Coordinates here are lateral, posterior and superior in millimetres.
fn mm([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x, -z, y) * 1000.
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn chart(p: Vec3, radius: f32) -> [f32; 2] {
    let h = PITCH * (radius + p.z).max(1e-6);
    [p.x, p.y].map(|v| (MID + v / h).clamp(1., N as f32 - 2.01))
}

fn cell([u, v]: [f32; 2]) -> usize {
    u.round() as usize * N + v.round() as usize
}

// Extend the observed region to the edge of the chart before filtering.
// Only use occupied cells as sources, never an extrapolated neighbour.
fn extend(grid: &mut [f32]) -> Result<(), String> {
    let observed: Vec<_> = (0..SIZE).filter(|&i| grid[i].is_finite()).collect();
    if observed.is_empty() {
        return Err("Missing cranial surface measurements".into());
    }
    for i in 0..SIZE {
        if !grid[i].is_finite() {
            let j = observed
                .iter()
                .copied()
                .min_by_key(|&j| (i / N).abs_diff(j / N).pow(2) + (i % N).abs_diff(j % N).pow(2))
                .unwrap();
            grid[i] = grid[j];
        }
    }
    Ok(())
}

struct Stencil {
    base: usize,
    u: [f32; 4],
    v: [f32; 4],
}

impl Stencil {
    fn new([u, v]: [f32; 2]) -> Self {
        let weights = |x: f32| {
            let t = x.fract();
            let s = 1. - t;
            [
                s * s * s,
                4. - 6. * t * t + 3. * t * t * t,
                4. - 6. * s * s + 3. * s * s * s,
                t * t * t,
            ]
            .map(|v| v / 6.)
        };
        Self {
            base: (u as usize - 1) * N + (v as usize - 1),
            u: weights(u),
            v: weights(v),
        }
    }

    fn sample(&self, grid: &[f32]) -> f32 {
        let mut sum = 0.;
        for i in 0..4 {
            let j = self.base + i * N;
            let row = &grid[j..j + 4];
            sum += self.u[i]
                * (self.v[0] * row[0]
                    + self.v[1] * row[1]
                    + self.v[2] * row[2]
                    + self.v[3] * row[3]);
        }
        sum
    }
}

/// Two cubic spline fields in a shared coordinate system. The first follows
/// the outer skull. The second transfers the displacement of the scalp.
#[derive(Clone, Debug)]
pub struct Scalp {
    centre: Vec3,
    outer: Vec<f32>,
    offset: Vec<f32>,
}

impl Scalp {
    /// Fit once on the complete rest cranium and both native epicranial
    /// aponeuroses, before projecting any tissues or refining their meshes.
    pub fn new(cranium: &Mesh, left: &Mesh, right: &Mesh) -> Result<Self, String> {
        for mesh in [cranium, left, right] {
            if mesh.vertices.is_empty()
                || mesh
                    .vertices
                    .iter()
                    .flatten()
                    .any(|v| !v.is_finite() || v.abs() >= 5.)
            {
                return Err("Invalid scalp registration surface".into());
            }
        }
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for p in cranium.vertices.iter().copied().map(mm) {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let centre = (lo + hi) * 0.5;
        let mut outer = vec![f32::NEG_INFINITY; SIZE];
        for &v in &cranium.vertices {
            let p = mm(v) - centre;
            let r = p.length();
            let id = cell(chart(p, r));
            outer[id] = outer[id].max(r);
        }
        extend(&mut outer)?;
        let mut offset = vec![0.; SIZE];
        let mut count = vec![0u32; SIZE];
        for &v in left.vertices.iter().chain(&right.vertices) {
            let p = mm(v) - centre;
            let r = p.length();
            let uv = chart(p, r);
            let id = cell(uv);
            // Estimate the mid-sheet instead of fitting its inner and outer
            // surfaces independently. 2 mm is a modelling clearance.
            offset[id] += Stencil::new(uv).sample(&outer) + 2. - r;
            count[id] += 1;
        }
        for (d, n) in offset.iter_mut().zip(count) {
            *d = if n == 0 { f32::NAN } else { *d / n as f32 };
        }
        extend(&mut offset)?;
        let field = Self {
            centre,
            outer,
            offset,
        };
        field.validate()?;
        Ok(field)
    }

    fn validate(&self) -> Result<(), String> {
        if !self.centre.is_finite()
            || self.centre.abs().max_element() > 5000.
            || self.outer.iter().any(|r| !(20.0..=160.).contains(r))
            || self.offset.iter().any(|d| !(-40.0..=40.).contains(d))
        {
            return Err("Invalid scalp fit".into());
        }
        Ok(())
    }

    /// 1,925 finite values, including the three centre coordinates.
    pub fn coefficients(&self) -> Vec<f32> {
        let mut data = Vec::with_capacity(3 + 2 * SIZE);
        data.extend(self.centre.to_array());
        data.extend_from_slice(&self.outer);
        data.extend_from_slice(&self.offset);
        data
    }

    pub fn from_coefficients(data: &[f32]) -> Result<Self, String> {
        if data.len() != 3 + 2 * SIZE {
            return Err("Incorrect scalp coefficient count".into());
        }
        let field = Self {
            centre: Vec3::from_slice(data),
            outer: data[3..3 + SIZE].to_vec(),
            offset: data[3 + SIZE..].to_vec(),
        };
        field.validate()?;
        Ok(field)
    }

    /// Map one assembled tissue at its display resolution. A few very thin faces
    /// closing the sagittal cuts span several centimetres. Their vertices
    /// sample different parts of the smooth field, so the resulting straight
    /// chords can invert those faces. Project only affected vertices onto
    /// a small positive signed area bound in the original tangent plane.
    pub fn map_surface(
        &self,
        vertices: &mut [[f32; 3]],
        triangles: &[[u32; 3]],
    ) -> Result<(), String> {
        if vertices.iter().flatten().any(|v| !v.is_finite())
            || triangles
                .iter()
                .flatten()
                .any(|&i| i as usize >= vertices.len())
        {
            return Err("Invalid scalp surface".into());
        }
        let original = vertices.to_vec();
        for p in vertices.iter_mut() {
            *p = self.map(*p);
        }
        for _ in 0..24 {
            let mut changed = false;
            for &face in triangles {
                let ids = face.map(|i| i as usize);
                let active = ids.map(|i| original[i] != vertices[i]);
                if !active.iter().any(|&x| x) {
                    continue;
                }
                let [a, b, c] = ids.map(|i| Vec3::from(original[i]));
                let n = (b - a).cross(c - a);
                let area = n.length_squared();
                if area <= 1e-28 {
                    continue;
                }
                let [a, b, c] = ids.map(|i| Vec3::from(vertices[i]));
                let signed = (b - a).cross(c - a).dot(n);
                if signed >= 0.08 * area {
                    continue;
                }
                let error = 0.1 * area - signed;
                let mut grad = [c - b, a - c, b - a].map(|e| n.cross(e));
                for (g, movable) in grad.iter_mut().zip(active) {
                    if !movable {
                        *g = Vec3::ZERO;
                    }
                }
                let d: f32 = grad.iter().map(|g| g.length_squared()).sum();
                if d <= 1e-36 {
                    continue;
                }
                for (i, g) in ids.into_iter().zip(grad) {
                    let p = Vec3::from(vertices[i]);
                    vertices[i] = (p + g * (error / d)).to_array();
                }
                changed = true;
            }
            if !changed {
                break;
            }
        }
        Ok(())
    }

    /// Apply once to each affected point in canonical metres. Return points
    /// outside the active cap with their original float bits.
    pub fn map(&self, point: [f32; 3]) -> [f32; 3] {
        let p = mm(point) - self.centre;
        // Below -0.425 times the outer radius the cap is identically zero.
        if p.z <= -68. || p.x.abs() >= 76. {
            return point;
        }
        let radius = p.length();
        if !(52.0..=160.).contains(&radius) {
            return point;
        }
        let u = p / radius;
        let cap = smooth((u.z + 0.035 + 0.39 * smooth(u.y / 0.8)) / 0.43)
            * smooth((76. - p.x.abs()) / 14.)
            * smooth((radius - 52.) / 14.)
            * smooth((160. - radius) / 24.);
        if cap == 0. {
            return point;
        }
        let weight = cap * smooth((0.86 - u.x.abs()) / 0.30);
        let guard = weight.max(cap * smooth((u.z - 0.21) / 0.20));
        if guard == 0. {
            return point;
        }
        let field = Stencil::new(chart(p, radius));
        let gap = radius - field.sample(&self.outer);
        // Compress the gap locally when a deeper layer would otherwise be
        // pushed through the skull. Retain radial separation between layers.
        let nominal = weight * field.sample(&self.offset);
        let limit = guard * (1.1 - 0.78 * gap);
        // A compact smooth maximum keeps the transition between full
        // translation and compression differentiable across thin sheets.
        let width = 4. * guard;
        let t = (1. - (nominal - limit).abs() / width).max(0.);
        let shift = nominal.max(limit) + 0.25 * width * t * t;
        if shift == 0. {
            return point;
        }
        let result = Vec3::from(point) + Vec3::new(u.x, u.z, -u.y) * (0.001 * shift);
        result.to_array()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Scalp {
        Scalp {
            centre: Vec3::new(0., 0., 1630.),
            outer: vec![90.; SIZE],
            offset: vec![-12.; SIZE],
        }
    }

    #[test]
    fn roundtrip_and_reject_invalid_fits() {
        let mut data = fixture().coefficients();
        assert_eq!(data.len(), 1925);
        assert_eq!(
            Scalp::from_coefficients(&data).unwrap().coefficients(),
            data
        );
        assert!(Scalp::from_coefficients(&data[1..]).is_err());
        for (i, v) in [(0, f32::NAN), (3, 0.), (3 + SIZE, f32::INFINITY)] {
            let old = data[i];
            data[i] = v;
            assert!(Scalp::from_coefficients(&data).is_err());
            data[i] = old;
        }
    }

    #[test]
    fn validate_surface_before_deformation() {
        let field = fixture();
        let original = [[0., 1.73, 0.], [0.001, 1.73, 0.], [0., 1.73, 0.001]];
        let mut points = original;
        assert!(field.map_surface(&mut points, &[[0, 1, 3]]).is_err());
        assert_eq!(points, original);
        field.map_surface(&mut points, &[[0, 1, 2]]).unwrap();
        assert_eq!(points, original.map(|p| field.map(p)));
        points[0][0] = f32::NAN;
        assert!(field.map_surface(&mut points, &[[0, 1, 2]]).is_err());
    }

    #[test]
    fn preserve_remote_points_and_shell_order() {
        let field = fixture();
        for p in [
            [0., 1.56, 0.143],
            [0.03, 1.60, 0.09],
            [-0.08, 1.61, -0.03],
            [0., 0., 0.],
        ] {
            assert_eq!(field.map(p), p);
        }
        let mut prior = 1.72;
        for i in 0..200 {
            let z = 1.72 + i as f32 * 0.0001;
            let now = field.map([0., z, 0.])[1];
            assert!(now > prior);
            prior = now;
        }
        assert!(prior < 1.73);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires the private native assembly"]
    fn native_shell_registration() {
        let body = crate::reference();
        let mesh = |name: &str| body.meshes.iter().find(|m| m.name == name).unwrap();
        let l = mesh("Epicranial aponeurosis.l");
        let r = mesh("Epicranial aponeurosis.r");
        let fit = Scalp::new(mesh("Cranium"), l, r).unwrap();
        let decoded = Scalp::from_coefficients(&fit.coefficients()).unwrap();
        for m in [
            l,
            r,
            mesh("Skin   |   Outer surface"),
            mesh("Adipose   |   Subcutaneous envelope"),
        ] {
            let mut count = 0;
            let mut before = 0.;
            let mut after = 0.;
            let mut min_gap = f32::INFINITY;
            let mut mapped = Vec::with_capacity(m.vertices.len());
            for &p in &m.vertices {
                let q = fit.map(p);
                assert_eq!(q, decoded.map(p));
                mapped.push(q);
                if q == p {
                    continue;
                }
                let v = mm(p) - fit.centre;
                let r0 = v.length();
                let r1 = (mm(q) - fit.centre).length();
                let surface = Stencil::new(chart(v, r0)).sample(&fit.outer);
                min_gap = min_gap.min(r1 - surface);
                before += r0 - surface;
                after += r1 - surface;
                count += 1;
            }
            assert!(count > 9000);
            before /= count as f32;
            after /= count as f32;
            eprintln!(
                "{} moved {count}, mean gap {before:.2} -> {after:.2} mm, minimum {min_gap:.2} mm",
                m.name
            );
            assert!(after < before - 2.);
            if m.name.starts_with("Epicranial") {
                assert!(min_gap > 0.);
                mapped.clone_from(&m.vertices);
                fit.map_surface(&mut mapped, &m.triangles).unwrap();
            }
            let cross = |points: &[[f32; 3]], face: [u32; 3]| {
                let [a, b, c] = face.map(|i| Vec3::from(points[i as usize]));
                (b - a).cross(c - a)
            };
            for &face in &m.triangles {
                assert!(cross(&m.vertices, face).dot(cross(&mapped, face)) >= 0.);
            }
        }
        for &v in &mesh("Nasal septal cartilage").vertices {
            assert_eq!(fit.map(v), v);
        }
    }
}
