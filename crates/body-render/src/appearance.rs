//! Look and motion are small uniform updates. No copy of a mesh is needed
//! to change a proportion, dye a fibre, or advance the animation.
use crate::{Renderer, motion};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Pose {
    #[default]
    Rest,
    Walk(f32),
    Idle(f32),
    Look(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appearance {
    /// Face width, jaw width, chin length, cheekbone projection.
    pub shape: [f32; 4],
    /// Nose width, nose depth, brow height, distance between eyes.
    pub features: [f32; 4],
    /// Signed facial proportions followed by nonnegative skin detail weights.
    pub sculpt: [[f32; 4]; 4],
    pub contours: [f32; 4],
    pub detail: [[f32; 4]; 2],
    pub regions: [[f32; 4]; 8],
    /// Knit pattern and sRGB base dye.
    pub style: [f32; 4],
    /// Skin tone, warmth, freckle amount, seed offset.
    pub skin: [f32; 4],
    /// Linear pigment and blend factor. Zero preserves the original.
    pub iris: [f32; 4],
    pub hair: [f32; 4],
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            shape: [0.; 4],
            features: [0.; 4],
            sculpt: [[0.; 4]; 4],
            contours: [0.; 4],
            detail: [[0.; 4]; 2],
            regions: [[0.; 4]; 8],
            style: [0., 41. / 255., 53. / 255., 67. / 255.],
            skin: [0.; 4],
            iris: [0.; 4],
            hair: [0.; 4],
        }
    }
}

pub(super) type Scene = [[f32; 4]; 33 + motion::ROWS];

impl Appearance {
    fn has_sculpt(&self) -> bool {
        self.sculpt[..3] != [[0.; 4]; 3] || self.sculpt[3][0] != 0.
    }

    fn checked(self) -> Self {
        fn scaled(x: f32) -> f32 {
            if x.is_finite() { x.clamp(-1., 1.) } else { 0. }
        }
        fn positive(x: f32) -> f32 {
            scaled(x).max(0.)
        }
        let [pattern, r, g, b] = self.style;
        let [tone, warmth, freckles, seed] = self.skin;
        Self {
            shape: self.shape.map(scaled),
            features: self.features.map(scaled),
            sculpt: std::array::from_fn(|i| {
                if i == 3 {
                    self.sculpt[i].map(positive)
                } else {
                    self.sculpt[i].map(scaled)
                }
            }),
            contours: self.contours.map(scaled),
            detail: [self.detail[0].map(scaled), self.detail[1].map(positive)],
            regions: self.regions.map(|row| row.map(scaled)),
            style: [
                (positive(pattern * 0.5) * 2.).round(),
                positive(r),
                positive(g),
                positive(b),
            ],
            skin: [
                scaled(tone),
                scaled(warmth),
                positive(freckles),
                positive(seed),
            ],
            iris: self.iris.map(positive),
            hair: self.hair.map(positive),
        }
    }

    /// Bounds used by static pages are expressed in the rest frame.
    pub(super) fn margin(&self, pose: Pose) -> f32 {
        match pose {
            Pose::Walk(_) => 0.70,
            Pose::Idle(_) | Pose::Look(_) => 0.16,
            Pose::Rest
                if self.shape != [0.; 4]
                    || self.features != [0.; 4]
                    || self.has_sculpt()
                    || self.contours != [0.; 4]
                    || self.detail[0] != [0.; 4]
                    || self.regions != [[0.; 4]; 8] =>
            {
                0.045
            }
            Pose::Rest => 0.,
        }
    }

    pub(super) fn scene(&self, pose: Pose, view: [[f32; 4]; 7]) -> Scene {
        let mut scene = [[0.; 4]; 33 + motion::ROWS];
        scene[..7].copy_from_slice(&view);
        scene[7..13].copy_from_slice(&[
            self.shape,
            self.features,
            self.style,
            self.skin,
            self.iris,
            self.hair,
        ]);
        scene[14 + motion::ROWS..22 + motion::ROWS].copy_from_slice(&self.regions);
        scene[24 + motion::ROWS..26 + motion::ROWS].copy_from_slice(&self.detail);
        scene[26 + motion::ROWS] = self.contours;
        scene[27 + motion::ROWS..31 + motion::ROWS].copy_from_slice(&self.sculpt);
        scene[4][3] = u8::from(
            self.has_sculpt()
                || self.contours != [0.; 4]
                || self.detail[0] != [0.; 4]
                || self.regions != [[0.; 4]; 8],
        ) as f32;
        let phase = |t: f32| if t.is_finite() { t.rem_euclid(1.) } else { 0. };
        let bones = match pose {
            Pose::Rest => return scene,
            Pose::Walk(t) => motion::walk(phase(t)),
            Pose::Idle(t) => motion::idle(phase(t)),
            Pose::Look(t) => motion::look(phase(t)),
        };
        scene[13][0] = 1.;
        scene[14..14 + motion::ROWS].copy_from_slice(&bones);
        scene
    }
}

impl Renderer {
    pub fn set_appearance(&mut self, look: Appearance) {
        self.appearance = look.checked();
    }

    pub fn set_pose(&mut self, pose: Pose) {
        self.pose = pose;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sculpt_registers_do_not_overwrite_motion_or_composition() {
        let mut look = Appearance::default();
        look.sculpt[1] = [-2., 0.5, f32::NAN, 2.];
        look.sculpt[3] = [-1., 0.4, 2., f32::INFINITY];
        let scene = look.checked().scene(Pose::Walk(0.4), [[0.; 4]; 7]);
        assert_eq!(scene[4][3], 1.);
        assert_eq!(scene[62..64], [[0.; 4]; 2]);
        assert_eq!(scene[68], [-1., 0.5, 0., 1.]);
        assert_eq!(scene[70], [0., 0.4, 1., 0.]);
    }

    #[test]
    fn neutral_uniform_and_clip_loop() {
        let look = Appearance::default();
        let scene = |p| look.scene(p, [[0.; 4]; 7]);
        assert_eq!(size_of::<Scene>(), 73 * 16);
        assert!(scene(Pose::Rest)[13..].iter().flatten().all(|&x| x == 0.));
        for clip in [Pose::Walk, Pose::Idle, Pose::Look] {
            assert_eq!(scene(clip(0.)), scene(clip(1.)));
            assert_eq!(scene(clip(0.))[13][0], 1.);
            assert_ne!(scene(clip(0.)), scene(clip(0.37)));
        }
    }

    #[test]
    fn unsafe_controls_do_not_reach_the_shader() {
        let a = Appearance {
            shape: [100., f32::INFINITY, -3., f32::NAN],
            style: [3., -4., 5., 0.2],
            ..Default::default()
        }
        .checked();
        assert_eq!(a.shape, [1., 0., -1., 0.]);
        assert_eq!(a.style, [2., 0., 1., 0.2]);
        assert!(
            a.scene(Pose::Walk(f32::NAN), [[0.; 4]; 7])
                .iter()
                .flatten()
                .all(|x| x.is_finite())
        );
    }
}
