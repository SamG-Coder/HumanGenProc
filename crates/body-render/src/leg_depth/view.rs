//! Comparable depth and distance maps. Every panel samples one ray grid.
//! Contours are annotations only and never enter the probe or measurements.
use super::{Channel as C, Maps, PIXELS, WIDTH};

pub const PANELS: usize = 5;
type Rgb = [u8; 3];
const BACKGROUND: Rgb = [12, 26, 35];
const CROSSING: Rgb = [255, 78, 188];
const DEPTH: [Rgb; 5] = [
    [41, 53, 97],
    [46, 89, 141],
    [32, 152, 165],
    [100, 208, 189],
    [235, 247, 212],
];
const HEAT: [Rgb; 5] = [
    [57, 60, 141],
    [13, 146, 180],
    [74, 204, 170],
    [251, 212, 99],
    [245, 82, 51],
];
const MAXIMA: [f32; PANELS] = [120., 60., 10., 50., 32.];

#[derive(Clone, Copy)]
pub struct Analysis {
    pub heat: bool,
    pub contours: bool,
    pub scale: f32,
    pub lateral: bool,
}

fn gradient(stops: &[Rgb; 5], t: f32) -> Rgb {
    let p = t.clamp(0., 1.) * 4.;
    let j = (p as usize).min(3);
    std::array::from_fn(|k| {
        let a = stops[j][k] as f32;
        (a + (p - j as f32) * (stops[j + 1][k] as f32 - a) + 0.5) as u8
    })
}

fn overlap(a: Option<f32>, b: Option<f32>) -> Option<f32> {
    Some(a? - b?)
}

impl Analysis {
    pub fn labels(self) -> [&'static str; PANELS] {
        if self.heat {
            [
                "Skin to bone",
                "Skin to muscle",
                "Fat shell thickness",
                "Nearest support",
                "Skin shift from 12%",
            ]
        } else {
            [
                "Skeleton",
                "Muscles & tendons",
                "Fat shell",
                "Skin surface",
                "Layer overlay",
            ]
        }
    }

    pub fn range(self, panel: usize) -> f32 {
        if self.heat {
            MAXIMA[panel]
        } else if self.lateral {
            WIDTH as f32 / 2. * self.scale
        } else {
            WIDTH as f32 * self.scale
        }
    }

    pub fn probe(self, maps: &Maps, i: usize) -> [Option<f32>; PANELS] {
        let s = |c| maps.sample(c, i);
        let skin = s(C::Skin);
        let samples = if self.heat {
            [
                overlap(skin, s(C::Bone)),
                overlap(skin, s(C::Muscle)),
                s(C::Thickness),
                s(C::Nearest),
                s(C::Travel),
            ]
        } else {
            // Distance from one common plane outside every surface.
            [s(C::Bone), s(C::Muscle), s(C::Fat), skin, None]
                .map(|depth| depth.map(|d| WIDTH as f32 * 0.5 - d))
        };
        samples.map(|v| v.map(|x| x * self.scale))
    }

    fn overlay(maps: &Maps, i: usize) -> Rgb {
        for (layer, colour) in [
            (C::Bone, [247, 221, 167]),
            (C::Muscle, [217, 99, 86]),
            (C::Fat, [51, 183, 162]),
            (C::Skin, [55, 93, 122]),
        ] {
            if maps.sample(layer, i).is_some() {
                return colour;
            }
        }
        BACKGROUND
    }

    /// Reuse the five RGBA planes when changing display mode.
    pub fn paint(self, maps: &Maps, output: &mut [Vec<u8>; PANELS]) {
        for plane in &mut *output {
            plane.resize(4 * PIXELS, 255)
        }
        let ramps: [Rgb; 256] = std::array::from_fn(|i| {
            let t = i as f32 / 255.;
            if self.heat {
                gradient(&HEAT, t)
            } else {
                gradient(&DEPTH, 1. - t)
            }
        });
        for i in 0..PIXELS {
            let x = i % WIDTH;
            let y = i / WIDTH;
            let samples = self.probe(maps, i);
            let skin = maps.sample(C::Skin, i).is_some();
            let hatch = if (x + y) % 14 < 5 {
                [61, 77, 89]
            } else {
                [34, 50, 64]
            };
            let rim = |c| {
                if !self.contours || maps.sample(c, i).is_none() {
                    return false;
                }
                [
                    i.saturating_sub(2),
                    i + 2,
                    i.saturating_sub(WIDTH * 2),
                    i + WIDTH * 2,
                ]
                .iter()
                .any(|&j| maps.sample(c, j).is_none())
            };
            let bone = rim(C::Bone);
            let muscle = rim(C::Muscle);
            let outline = rim(C::Skin);
            for (panel, &sample) in samples.iter().enumerate() {
                let composite = !self.heat && panel == 4;
                let mut rgb = if composite {
                    Self::overlay(maps, i)
                } else if let Some(v) = sample {
                    if self.heat && v < 0. {
                        CROSSING
                    } else {
                        ramps[((v / self.range(panel)) * 255.).clamp(0., 255.) as usize]
                    }
                } else if skin && panel == 2 {
                    // The evaluated T02 mesh has no upper-thigh samples.
                    hatch
                } else {
                    BACKGROUND
                };
                if outline {
                    rgb = [197, 232, 233];
                } else if bone && panel != 0 && !composite {
                    rgb = [255, 228, 166];
                } else if muscle && panel > 1 && !composite {
                    rgb = [243, 153, 143];
                }
                output[panel][4 * i..4 * i + 3].copy_from_slice(&rgb);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leg_depth::{CHANNELS, MISSING, SCALE};

    #[test]
    fn heat_preserves_crossings_gaps_and_height_scale() {
        let mut values = vec![MISSING; CHANNELS * PIXELS];
        for (c, d) in [
            (C::Bone, 60),
            (C::Muscle, 113),
            (C::Skin, 110),
            (C::Nearest, 2),
            (C::Travel, 0),
        ] {
            values[c as usize * PIXELS] = d * SCALE as i16;
        }
        let m = Maps(values);
        let view = Analysis {
            heat: true,
            scale: 1.125,
            contours: false,
            lateral: true,
        };
        assert_eq!(
            view.probe(&m, 0),
            [Some(56.25), Some(-3.375), None, Some(2.25), Some(0.)]
        );
        let depth = Analysis {
            heat: false,
            ..view
        };
        assert_eq!(depth.probe(&m, 0)[3], Some(137.25));
        assert_eq!(depth.probe(&m, 1), [None; PANELS]);
        let mut output = Default::default();
        view.paint(&m, &mut output);
        assert_eq!(output[1][..3], CROSSING);
        assert_ne!(output[2][..3], output[4][..3]);
    }
}
