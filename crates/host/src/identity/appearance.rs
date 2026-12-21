use super::Identity;
use human_body_render::Appearance;

// Colours are specified in display sRGB. The pigment shader samples linear
// light, while the knit shader transforms its own base dye.
fn srgb(hex: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| ((hex >> shift) & 255) as f32 / 255.)
}

fn pigment(index: u8, palette: &[u32]) -> [f32; 4] {
    if index == 0 {
        return [0.; 4];
    }
    let [r, g, b] = srgb(palette[index as usize - 1]).map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    [r, g, b, 1.]
}

impl Identity {
    pub(crate) fn appearance(self, seed: u32) -> Appearance {
        let [r, g, b] =
            srgb([0x293543, 0x333336, 0x21473e, 0x204b7a, 0x643344, 0x556378][self.dye as usize]);
        let [a, b1, c, d, e, f, g1, h] = self.face.map(|n| f32::from(n) / 100.);
        Appearance {
            shape: [a, b1, c, d],
            sculpt: std::array::from_fn(|i| {
                std::array::from_fn(|j| f32::from(self.sculpt[4 * i + j]) / 100.)
            }),
            contours: self.contours.map(|v| f32::from(v) / 100.),
            detail: std::array::from_fn(|i| {
                std::array::from_fn(|j| f32::from(self.detail[i * 4 + j]) / 100.)
            }),
            regions: std::array::from_fn(|i| {
                std::array::from_fn(|j| f32::from(self.regions[i * 4 + j]) / 100.)
            }),
            features: [e, f, g1, h],
            style: [f32::from(self.knit), r, g, b],
            skin: [
                f32::from(self.tone) / 100.,
                f32::from(self.warmth) / 100.,
                f32::from(self.freckles) / 100.,
                seed as f32 / 999999.,
            ],
            iris: pigment(
                self.iris,
                &[0x5483ad, 0x82919b, 0x648766, 0x8e773d, 0x70442b],
            ),
            hair: pigment(
                self.pigment,
                &[0x201c1b, 0x54331e, 0x773923, 0x926338, 0xc19961, 0xa9a5a1],
            ),
        }
    }
}
