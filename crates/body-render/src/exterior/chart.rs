//! Curved and planar charts anchored in the registered skin.
//! Store the original mesh UVs. Rasterise the visible rest location between
//! those vertices so a pigment smaller than a triangle can still be sampled.
use super::regions::{self, Region};
use glam::{Vec2, Vec3, Vec4};

pub(super) const SIZE: u32 = 1024;
pub(super) const HEIGHT: u32 = 8 * SIZE;
const SIDE: usize = SIZE as usize;
const UNUSED: [f32; 2] = [-1.; 2];

#[derive(Default)]
pub(super) struct Chart {
    pub samples: Vec<[f32; 4]>,
}

fn uv(p: Vec3) -> [f32; 2] {
    // Wrap around the temple. As the view turns towards the ear, a
    // simple frontal projection would collapse the entire side into a
    // few horizontal rows. Keep the central lip and lid scale in metres.
    let angle = p.x.atan2(p.z + 0.022);
    let front = angle.cos();
    let lateral = 0.078 * angle + 0.40 * p.x * front * front;
    let st = Vec2::splat(0.5)
        + Vec2::new(lateral, (p.y - 1.6) * (1.08 - 0.08 * front)) / Vec2::new(0.228, 0.316);
    if p.z > -0.022 && st.min_element() > 0. && st.max_element() < 1. {
        st.to_array()
    } else {
        UNUSED
    }
}

pub(super) fn eyes(source: &[[u32; 6]], vertices: &[[f32; 12]]) -> Vec<[f32; 2]> {
    source
        .iter()
        .zip(vertices)
        .map(|(raw, vertex)| {
            if !matches!(vertex[3] as u32, 3..=5) {
                return UNUSED;
            }
            let x = f32::from_bits(raw[0]);
            let y = f32::from_bits(raw[1]);
            let side = x.signum();
            let s = ((x - side * 0.0328) / 0.032).clamp(-0.497, 0.497);
            let t = ((y - 1.5977) / 0.016).clamp(-0.495, 0.495);
            [
                0.5 + side * 0.25 + s * 0.5,
                (1.125 + t * 0.25) * SIZE as f32 / HEIGHT as f32,
            ]
        })
        .collect()
}

impl Chart {
    pub fn add(
        &mut self,
        source: &[[u32; 6]],
        vertices: &mut Vec<[f32; 12]>,
        indices: &mut [u32],
        original_count: usize,
    ) -> Vec<[f32; 2]> {
        self.samples.resize(SIDE * HEIGHT as usize, [0.; 4]);
        let points: Vec<_> = source
            .iter()
            .map(|&[x, y, z, ..]| Vec3::from_array([x, y, z].map(f32::from_bits)))
            .collect();
        let plates = super::nails::Plates::new(&points, vertices, indices);
        let point = |i: usize| points[i];
        let projected: Vec<_> = vertices
            .iter()
            .enumerate()
            .map(|(i, v)| {
                if v[3] != 1. {
                    return None;
                }
                let p = point(i);
                let st = uv(p);
                if st != UNUSED {
                    Some((Region::Head, Vec2::from_array(st) * SIZE as f32))
                } else {
                    regions::body(p, Vec3::new(v[4], v[5], v[6]), i >= original_count)
                }
            })
            .collect();
        let mut seam = Vec::new();
        for (index, face) in indices.chunks_exact(3).enumerate() {
            let ix = [face[0], face[1], face[2]].map(|i| i as usize);
            let [Some((region, a)), Some((b_region, b)), Some((c_region, c))] =
                ix.map(|i| projected[i])
            else {
                continue;
            };
            let xy = [a, b, c].map(|p| p - 0.5);
            let span = a.max(b).max(c) - a.min(b).min(c);
            if region != b_region || region != c_region || span.x > 128. || span.y > 128. {
                seam.push(index);
                continue;
            }
            let data = ix.map(|i| point(i).extend(vertices[i][11]));
            self.triangle(region, xy, data);
        }
        plates.project(&mut self.samples[SIDE * 1280..SIDE * 4608]);
        let mut uv: Vec<_> = projected
            .into_iter()
            .enumerate()
            .map(|(i, site)| {
                let Some((region, st)) = site else {
                    return UNUSED;
                };
                // A folded ear, thumb or nostril can project onto the same
                // texels as another surface. Keep its own vertex pigment
                // where the nearest part is too far away in three dimensions.
                let sample = Vec4::from_array(self.samples[st.y as usize * SIDE + st.x as usize]);
                let limit = match region {
                    Region::Head => 0.0024,
                    Region::Hand(_) | Region::Foot(_) => 0.0038,
                    _ => 0.008,
                };
                if sample.w == 0. || sample.truncate().distance_squared(point(i)) > limit * limit {
                    UNUSED
                } else {
                    (st / Vec2::new(SIZE as f32, HEIGHT as f32)).to_array()
                }
            })
            .collect();
        // A crossed chart must be plain. Only split its corners: erasing
        // UVs on the shared vertices also erases both neighbouring rows.
        let mut plain = vec![None; vertices.len()];
        for index in seam {
            let face = &mut indices[3 * index..3 * index + 3];
            if face.iter().all(|&i| uv[i as usize] != UNUSED) {
                for i in face {
                    let old = *i as usize;
                    *i = *plain[old].get_or_insert_with(|| {
                        let copy = vertices.len() as u32;
                        vertices.push(vertices[old]);
                        uv.push(UNUSED);
                        copy
                    });
                }
            }
        }
        uv
    }

    fn triangle(&mut self, region: Region, [a, b, c]: [Vec2; 3], [p, q, r]: [Vec4; 3]) {
        let low = a
            .min(b)
            .min(c)
            .ceil()
            .as_uvec2()
            .min(glam::UVec2::new(SIZE - 1, HEIGHT - 1));
        let high = a
            .max(b)
            .max(c)
            .floor()
            .as_uvec2()
            .min(glam::UVec2::new(SIZE - 1, HEIGHT - 1));
        let du = b - a;
        let dv = c - a;
        let det = du.perp_dot(dv);
        if det < 1.0e-7 {
            return;
        }
        for y in low.y..=high.y {
            for x in low.x..=high.x {
                let d = Vec2::new(x as f32, y as f32) - a;
                let u = d.perp_dot(dv) / det;
                let v = du.perp_dot(d) / det;
                if u.min(v).min(1. - u - v) < -1.0e-5 {
                    continue;
                }
                let sample = p + u * (q - p) + v * (r - p);
                let target = &mut self.samples[y as usize * SIDE + x as usize];
                // The outward skin wins where the helix overlaps the skull.
                if target[3] == 0.
                    || region.depth(sample.truncate())
                        > region.depth(Vec4::from_array(*target).truncate())
                {
                    *target = sample.to_array();
                }
            }
        }
    }
}

#[test]
fn only_the_nearest_registered_skin_contributes() {
    let mut chart = Chart {
        samples: vec![[0.; 4]; SIDE * SIDE],
    };
    let xy = [Vec2::ZERO, Vec2::X * 4., Vec2::Y * 4.];
    let p = Vec4::new(0., 1.6, 0.08, 0.45);
    chart.triangle(Region::Head, xy, [p, p + Vec4::X, p + Vec4::Y]);
    chart.triangle(Region::Head, xy, [p - Vec4::Z * 0.01; 3]);
    assert_eq!(
        chart.samples[SIDE + 1],
        (p + 0.25 * (Vec4::X + Vec4::Y)).to_array()
    );
    assert_eq!(chart.samples[3 * SIDE + 3], [0.; 4]);
    assert_eq!(uv(Vec3::ZERO), UNUSED);
    assert_eq!(uv(Vec3::new(0., 1.6, 0.1)), [0.5; 2]);
}
