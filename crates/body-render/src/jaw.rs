//! Jaw channel from PSN511-motion/motion/axial.py. The original Blender
//! drivers use piecewise linear tables and XYZ Euler order in millimetres.
//! Use the engine basis (x,z,-y), then compose with the active head pose.
use super::{Renderer, gpu, pages::Page};
use glam::{Quat, Vec3};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Jaw {
    pub open_deg: f32,
    pub protrusion: f32,
    pub glide: f32,
}

pub const MAX_OPEN: f32 = 27.4;
const UPPER_INDICES: u32 = 345_798 * 3; // Original Tooth 01 through 16, both LODs.
pub const TEETH: u32 = 1 << 2;
const MANDIBLE: u32 = 1 << 3;
const HYOID: u32 = 1 << 6;
const LOWER: u32 = 0x80000000;
const UPPER: u32 = 0x08000000;
const THROAT: u32 = 0x04000000;

fn table(t: f32, rows: &[(f32, f32)]) -> f32 {
    for p in rows.windows(2) {
        let [(x, y), (u, v)] = [p[0], p[1]];
        if t <= u {
            return y + (v - y) * (t - x) / (u - x);
        }
    }
    rows[rows.len() - 1].1
}

impl Jaw {
    pub fn checked(self) -> Result<Self, &'static str> {
        if !(0.0..=MAX_OPEN).contains(&self.open_deg)
            || !(0.0..=1.).contains(&self.protrusion)
            || !(-1.0..=1.).contains(&self.glide)
        {
            return Err(
                "Jaw opening must be 0 to 27.4 degrees, protrusion 0 to 1 and glide -1 to 1",
            );
        }
        Ok(self)
    }

    pub(crate) fn uniforms(self) -> [[f32; 4]; 2] {
        let release = table(
            self.protrusion,
            &[
                (0., 0.),
                (0.1, 0.85),
                (0.2, 2.2),
                (0.3, 3.1),
                (0.4, 3.57),
                (0.55, 3.58),
                (1., 3.02),
            ],
        );
        let lateral = table(
            self.glide.abs(),
            &[
                (0., 0.),
                (0.05, 0.73),
                (0.1, 2.05),
                (0.2, 3.9),
                (0.4, 5.1),
                (0.6, 5.6),
                (0.8, 6.4),
                (1., 7.5),
            ],
        );
        let gain = table(
            self.open_deg,
            &[
                (0., 1.),
                (4., 0.72),
                (10., 0.24),
                (18., 0.03),
                (MAX_OPEN, 0.),
            ],
        );
        let a = self.open_deg + release.max(lateral) * (1. - self.open_deg / MAX_OPEN);
        let b = self.protrusion * gain;
        let c = self.glide * gain;
        let q = Quat::from_rotation_y((2.7 * c).to_radians())
            * Quat::from_rotation_z((1.3 * c).to_radians())
            * Quat::from_rotation_x((a - 0.6 * b + 0.5 * c.abs()).to_radians());
        let travel = Vec3::new(
            0.94 * c,
            -10.19 * a / MAX_OPEN - 4.86 * b - 2.68 * c.abs(),
            10.62 * a / MAX_OPEN + 2.62 * b + 2.03 * c.abs(),
        ) * 0.001;
        [
            q.to_array(),
            travel.extend((a - 6.).max(0.) * 0.001).to_array(),
        ]
    }
}

impl Renderer {
    pub fn set_jaw(&mut self, jaw: Jaw) -> Result<(), &'static str> {
        self.jaw = jaw.checked()?;
        Ok(())
    }
    pub fn has_lip_binding(&self) -> bool {
        self.display.detail.as_ref().is_some_and(|d| d.has_mouth())
    }
}

// A baked page can contain the last upper and first lower tooth. Split at
// the original index boundary, never at an approximate height in world space.
// The pinned walk table contains Cranium 14, Mandible 39 and Hyoid 27.
pub(super) fn draw(pass: &mut gpu::RenderPass<'_>, page: &Page, captured: bool) -> bool {
    let first = page.baked.as_ref().map_or(0, |slice| slice.first_index);
    let mut draw = |start: u32, end: u32, tag: u32, bone: u32| {
        if start < end {
            let id = tag | if captured { 0x40000000 | bone } else { 0 };
            pass.draw_indexed(start..end, 0, id..id + 1);
        }
    };
    match page.bit {
        MANDIBLE => draw(0, page.count, LOWER, 39),
        HYOID => draw(0, page.count, THROAT, 27),
        TEETH => {
            let split = UPPER_INDICES.saturating_sub(first).min(page.count);
            draw(0, split, UPPER, 14);
            draw(split, page.count, LOWER | UPPER, 39);
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_transports_the_lower_incisor_with_the_hinge() {
        let pivot = Vec3::new(0., 1.584_997, 0.015000363);
        let edge = Vec3::new(0.00007, 1.536965, 0.0972);
        for (angle, expected) in [(0., 0.), (7., 0.0123), (15., 0.0254), (27.4, 0.0426)] {
            let [rot, t] = Jaw {
                open_deg: angle,
                ..Jaw::default()
            }
            .uniforms();
            let moved = pivot + Quat::from_array(rot) * (edge - pivot) + Vec3::from_slice(&t);
            assert!((edge.y - moved.y - expected).abs() < 0.0006);
        }
    }

    #[test]
    fn excursions_release_at_closure_and_taper_to_zero_at_maximum() {
        let left = Jaw {
            glide: 1.,
            ..Jaw::default()
        };
        let right = Jaw { glide: -1., ..left };
        assert_eq!(left.uniforms()[1][0], -right.uniforms()[1][0]);
        assert!(left.uniforms()[1][1] < 0.);
        let full = Jaw {
            open_deg: MAX_OPEN,
            ..Jaw::default()
        };
        assert_eq!(
            full.uniforms(),
            Jaw {
                protrusion: 1.,
                glide: 1.,
                ..full
            }
            .uniforms()
        );
        for n in [f32::NAN, f32::INFINITY, -0.001, 27.41] {
            assert!(
                Jaw {
                    open_deg: n,
                    ..full
                }
                .checked()
                .is_err()
            );
        }
    }
}
