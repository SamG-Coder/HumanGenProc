use glam::Vec3;
use human_model::Patch;

// position, normal/tangent and three material parameters. Skin and ribbons
// share a pipeline, but only the ribbon vertex buffer changes during edits.
pub type Vertex = [f32; 9];

pub fn skin(patch: &Patch) -> Vec<Vertex> {
    let mut normals = vec![Vec3::ZERO; patch.vertices.len()];
    let mut shadow = vec![0.0f32; normals.len()];
    for t in &patch.triangles {
        let [a, b, c] = t.map(|i| Vec3::from(patch.vertices[i as usize]));
        let n = (b - a).cross(c - a);
        for &i in t {
            normals[i as usize] += n;
        }
    }
    for s in &patch.strands {
        for (index, weight) in patch.triangles[s.triangle as usize]
            .into_iter()
            .zip(s.weights)
        {
            shadow[index as usize] += weight;
        }
    }
    patch
        .vertices
        .iter()
        .enumerate()
        .map(|(i, &[x, y, z])| {
            let [a, b, c] = normals[i].try_normalize().unwrap_or(Vec3::Z).to_array();
            [x, y, z, a, b, c, 0., shadow[i].clamp(0., 1.), -1.]
        })
        .collect()
}

pub fn ribbons(patch: &Patch) -> Vec<Vertex> {
    ribbon_slice(&patch.strands)
}

pub fn ribbon_slice(strands: &[human_model::Strand]) -> Vec<Vertex> {
    let mut vertices = Vec::with_capacity(strands.iter().map(|s| s.points.len() * 2).sum());
    for strand in strands {
        let pts = &strand.points;
        let tone = (strand.id.wrapping_mul(2654435761) >> 16) as f32 / 65535.;
        // The trimmed tail is a run of repeated tips. Share the exact same
        // ribbon cross section across that run to avoid tiny tip fans.
        let end = pts
            .windows(2)
            .rposition(|w| w[0] != w[1])
            .map_or(0, |i| i + 1);
        for (index, &[x, y, z]) in pts.iter().enumerate() {
            let i = index.min(end);
            let dir = Vec3::from(pts[(i + 1).min(end)]) - Vec3::from(pts[i.saturating_sub(1)]);
            let [a, b, c] = dir.try_normalize().unwrap_or(Vec3::Y).to_array();
            let t = i as f32 / (pts.len() - 1) as f32;
            // Nominal 95 µm diameter. Taper the original fibre, not cut ends.
            let radius = 0.0000475 * (1.1 - 0.2 * tone) * (1.0 - 0.89 * t * t);
            for side in [-radius, radius] {
                vertices.push([x, y, z, a, b, c, side, t, tone]);
            }
        }
    }
    vertices
}

pub fn indices(patch: &Patch) -> Vec<u32> {
    let mut start = 0;
    let mut result = Vec::new();
    for strand in &patch.strands {
        for i in 1..strand.points.len() as u32 {
            let a = start + 2 * i;
            result.extend_from_slice(&[a - 2, a - 1, a, a, a - 1, a + 1]);
        }
        start += strand.points.len() as u32 * 2;
    }
    result
}

pub struct Frame {
    centre: Vec3,
    half: Vec3,
}

impl Frame {
    pub fn new(patch: &Patch) -> Self {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for &p in patch
            .vertices
            .iter()
            .chain(patch.strands.iter().flat_map(|s| &s.points))
        {
            min = min.min(Vec3::from(p));
            max = max.max(Vec3::from(p));
        }
        Self {
            centre: (min + max) * 0.5,
            half: (max - min) * 0.5,
        }
    }

    pub fn camera(
        &self,
        yaw: f32,
        pitch: f32,
        zoom: f32,
        aspect: f32,
        manual_srgb: bool,
    ) -> [[f32; 4]; 4] {
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let eye = Vec3::new(sy * cp, sp, cy * cp);
        let right = Vec3::new(cy, 0., -sy);
        let up = eye.cross(right);
        let extent = (right.abs().dot(self.half) / aspect)
            .max(up.abs().dot(self.half))
            .max(0.0001);
        let scale = 0.9 * zoom / extent;
        [
            right.extend(scale / aspect).to_array(),
            up.extend(scale).to_array(),
            eye.extend(0.46 / self.half.length().max(0.0001)).to_array(),
            self.centre
                .extend(if manual_srgb { 1. } else { 0. })
                .to_array(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ribbon_indices_and_cut_tips_are_stable() {
        let mut patch = Patch::synthetic();
        let strand = &mut patch.strands[0];
        let tip = strand.points[2];
        strand.points[3..].fill(tip);
        let points = strand.points.len();
        let ribbons = ribbons(&patch);
        for section in ribbons[4..points * 2].chunks_exact(2) {
            assert_eq!(section, &ribbons[4..6]);
        }
        assert!(
            indices(&patch)
                .iter()
                .all(|&i| (i as usize) < ribbons.len())
        );
        assert!(ribbons.iter().flatten().all(|v| v.is_finite()));
    }

    #[test]
    fn framing_contains_the_untrimmed_patch() {
        let patch = Patch::synthetic();
        let frame = Frame::new(&patch);
        for aspect in [0.5, 1., 2.] {
            let camera = frame.camera(0.35, -0.45, 1., aspect, false);
            for position in patch
                .vertices
                .iter()
                .chain(patch.strands.iter().flat_map(|s| &s.points))
            {
                let local = Vec3::from(*position) - frame.centre;
                for (axis, bound) in camera.iter().zip([1., 1., 0.5]) {
                    let [x, y, z, scale] = *axis;
                    assert!((local.dot(Vec3::new(x, y, z)) * scale).abs() < bound);
                }
            }
        }
    }
}
