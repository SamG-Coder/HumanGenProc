//! Scene-linear skin response sampled on the pinned Groom mesh at frame 240.
//! Rest-space texture factors are reconstructed by the editable assembly.
//! These values are appearance controls.
use sha2::{Digest, Sha256};
use std::sync::{Arc, OnceLock};

const COUNT: usize = 134_709;
const DIGEST: &str = "fdfc88cf6f722bccc81784ecf907da4944b19103e8320f3b5813656ffea3d7ef";
const INVALID: &str = "Skin point attributes differ from the frame-240 reference";

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    response: f32,
    lag: f32,
    orbital: f32,
    pub rest_mm: [f32; 3],
    grain: f32,
    fine: f32,
    medium: f32,
    pore: f32,
    micro: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Controls {
    pub perfusion: f32,
    pub oxygenated_mix: f32,
    pub pulse_amount: f32,
    pub bpm: f32,
    pub fps: f32,
}

impl Default for Controls {
    /// Values saved on the live rig. UI reset values differ.
    fn default() -> Self {
        Self {
            perfusion: 0.18,
            oxygenated_mix: 0.78,
            pulse_amount: 0.018,
            bpm: 90.,
            fps: 30.,
        }
    }
}

pub struct Surface {
    pub linear_rgb: [f32; 3],
    pub roughness: f32,
    /// Input heights to Blender's three bump nodes, before screen derivatives.
    pub bump_heights: [f32; 3],
    pub orbital_bump_strength: f32,
}

fn floats<const N: usize>(bytes: &[u8]) -> [f32; N] {
    std::array::from_fn(|i| f32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()))
}

pub fn load(bytes: &[u8]) -> Result<Vec<Sample>, String> {
    Ok(samples(bytes)?.collect())
}

fn samples(bytes: &[u8]) -> Result<impl Iterator<Item = Sample> + '_, String> {
    if bytes.len() != COUNT * 44 || format!("{:x}", Sha256::digest(bytes)) != DIGEST {
        return Err(INVALID.into());
    }
    Ok(decode_rows(bytes))
}

/// Shade the procedural candidate. Reference loading always goes through
/// the independent digest check above.
pub fn generated_palette(bytes: &[u8]) -> Result<Vec<PackedSample>, String> {
    if bytes.len() != COUNT * 44
        || bytes
            .as_chunks::<4>()
            .0
            .iter()
            .any(|&b| !f32::from_le_bytes(b).is_finite())
    {
        return Err("Invalid generated skin fields".into());
    }
    let shader = Controls::default().at_frame(240.)?;
    Ok(decode_rows(bytes)
        .map(|row| shader.shade(&row).packed())
        .collect())
}

fn decode_rows(bytes: &[u8]) -> impl Iterator<Item = Sample> + '_ {
    bytes.chunks_exact(44).map(|row| {
        let [
            response,
            lag,
            orbital,
            x,
            y,
            z,
            grain,
            fine,
            medium,
            pore,
            micro,
        ] = floats(row);
        Sample {
            response,
            lag,
            orbital,
            rest_mm: [x, y, z],
            grain,
            fine,
            medium,
            pore,
            micro,
        }
    })
}

/// Linear RGB, material class and roughness in the renderer's vertex format.
pub type PackedSample = ([u8; 4], u8);

struct Palette {
    attributes: Arc<Vec<u8>>,
    colours: Box<[PackedSample]>,
}

/// One renderer's fixed frame-240 skin. Composition edits move the vertices
/// but leave the rest-space attributes, vertex order and shader controls fixed.
#[derive(Default)]
pub struct PaletteCache(OnceLock<Palette>);

impl PaletteCache {
    /// Check the original digest before populating the cache. Holding a strong
    /// reference keeps the verified bytes immutable. A separately allocated
    /// payload must match every byte, including after an Arc::make_mut edit.
    pub fn get(&self, bytes: &Arc<Vec<u8>>) -> Result<&[PackedSample], String> {
        if let Some(palette) = self.0.get() {
            if !Arc::ptr_eq(&palette.attributes, bytes) && palette.attributes != *bytes {
                return Err(INVALID.into());
            }
            return Ok(&palette.colours);
        }
        let rows = samples(bytes)?;
        let shader = Controls::default().at_frame(240.)?;
        let palette = self.0.get_or_init(|| Palette {
            attributes: Arc::clone(bytes),
            colours: rows.map(|sample| shader.shade(&sample).packed()).collect(),
        });
        Ok(&palette.colours)
    }
}

impl Surface {
    fn packed(&self) -> PackedSample {
        let encode = |x: f32| (x.clamp(0., 1.) * 255.).round() as u8;
        let [r, g, b] = self.linear_rgb.map(encode);
        ([r, g, b, 1], encode(self.roughness))
    }
}

struct Shader {
    perfusion: f32,
    pulse_amount: f32,
    phase: f32,
    tint: [f32; 3],
}

impl Controls {
    pub fn validate(&self) -> Result<(), String> {
        for (key, value, lo, hi) in [
            ("Skin perfusion", self.perfusion, -0.8, 0.8),
            ("Oxygenated colour mix", self.oxygenated_mix, 0., 1.),
            ("Pulse amount", self.pulse_amount, 0., 0.1),
            ("Pulse bpm", self.bpm, 40., 190.),
            ("Timing fps", self.fps, 1., 240.),
        ] {
            if !(lo..=hi).contains(&value) {
                return Err(format!("{key} must be in {lo}..={hi}"));
            }
        }
        Ok(())
    }

    pub fn shade(&self, s: &Sample, frame: f32) -> Result<Surface, String> {
        Ok(self.at_frame(frame)?.shade(s))
    }

    fn at_frame(&self, frame: f32) -> Result<Shader, String> {
        self.validate()?;
        // The scripted driver evaluates in double precision, then writes a float socket.
        let phase =
            (f64::from(frame) * 0.104719755 * f64::from(self.bpm) / f64::from(self.fps)) as f32;
        if !phase.is_finite() {
            return Err("Invalid pulse frame".into());
        }
        let arterial = [0.08989268, 0.0075944336, 0.01864894];
        let venous = [-0.049374618, -0.0555897, -0.02555381];
        let colour = self.oxygenated_mix;
        Ok(Shader {
            perfusion: self.perfusion,
            pulse_amount: self.pulse_amount,
            phase,
            tint: std::array::from_fn(|i| arterial[i] * colour + venous[i] * (1. - colour)),
        })
    }
}

impl Shader {
    fn shade(&self, s: &Sample) -> Surface {
        let flow = (self.perfusion + self.pulse_amount * (self.phase - s.lag).sin()) * s.response;
        let fine = (s.fine - 0.5) * 0.58 + (s.medium - 0.5) * 0.54;
        let t = ((s.pore - 0.025) / (0.36 - 0.025)).clamp(0., 1.);
        let pore = t * t * (3. - 2. * t);
        let mult = 1. + s.orbital * (fine + (pore - 1.) * 0.2);
        let f = ((s.grain - 0.26) / (0.74 - 0.26)).clamp(0., 1.);
        // Linear Color Ramp and vector-math constants from the evaluated skin material.
        let low = [0.45641103, 0.19461784, 0.116970666];
        let high = [0.55201143, 0.2704978, 0.1746474];
        let linear_rgb = std::array::from_fn(|i| {
            let base = (1. - f) * low[i] + f * high[i];
            (base + self.tint[i] * flow) * mult
        });
        Surface {
            linear_rgb,
            roughness: 0.49 + s.orbital * (fine - 0.072),
            bump_heights: [s.micro, s.grain, pore],
            orbital_bump_strength: s.orbital * 0.6,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Sample {
        Sample {
            response: 1.,
            lag: 0.,
            orbital: 0.,
            rest_mm: [0.; 3],
            grain: 0.26,
            fine: 0.5,
            medium: 0.5,
            pore: 0.,
            micro: 0.,
        }
    }

    #[test]
    fn pulse_phase_and_colour() {
        let mut c = Controls {
            oxygenated_mix: 1.,
            perfusion: 0.,
            pulse_amount: 0.1,
            ..Default::default()
        };
        let mut s = sample();
        let peak = c.shade(&s, 5.).unwrap();
        assert!((peak.linear_rgb[0] - 0.4654003).abs() < 1e-6);
        assert_eq!(peak.roughness, 0.49);
        s.lag = std::f32::consts::PI;
        assert!((c.shade(&s, 5.).unwrap().linear_rgb[0] - 0.44742176).abs() < 1e-6);
        c.pulse_amount = 0.;
        assert_eq!(
            c.shade(&s, 5.).unwrap().linear_rgb,
            c.shade(&s, 23.).unwrap().linear_rgb
        );
    }

    #[test]
    fn rejected_inputs() {
        assert!(load(&[]).is_err());
        let cache = PaletteCache::default();
        assert!(cache.get(&Arc::new(vec![])).is_err());
        assert!(cache.get(&Arc::new(vec![0; COUNT * 44])).is_err());
        assert!(cache.0.get().is_none());
        let mut c = Controls::default();
        assert!(c.shade(&sample(), f32::NAN).is_err());
        c.fps = 0.;
        assert!(c.validate().is_err());
        c.fps = 30.;
        c.oxygenated_mix = f32::NAN;
        assert!(c.validate().is_err());
    }

    #[test]
    fn packed_skin_uses_linear_rgb_and_class_one() {
        let controls = Controls {
            perfusion: 0.,
            pulse_amount: 0.,
            ..Default::default()
        };
        let shader = controls.at_frame(240.).unwrap();
        assert_eq!(shader.shade(&sample()).packed(), ([116, 50, 30, 1], 125));
    }

    #[test]
    #[ignore = "requires private Blender material capture"]
    fn palette_reuses_only_verified_skin() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/skin");
        let mut bytes = Arc::new(std::fs::read(root.join("attributes.bin")).unwrap());
        let cache = PaletteCache::default();
        let palette = cache.get(&bytes).unwrap();
        assert_eq!(palette.len(), COUNT);

        let controls = Controls::default();
        let encode = |x: f32| (x.clamp(0., 1.) * 255.).round() as u8;
        for (sample, &packed) in load(&bytes).unwrap().iter().zip(palette) {
            let surface = controls.shade(sample, 240.).unwrap();
            let [r, g, b] = surface.linear_rgb.map(encode);
            assert_eq!(packed, ([r, g, b, 1], encode(surface.roughness)));
        }

        let original = Arc::clone(&bytes);
        assert!(std::ptr::eq(cache.get(&original).unwrap(), palette));
        let last = bytes.len() - 1;
        Arc::make_mut(&mut bytes)[last] ^= 1;
        assert!(cache.get(&bytes).is_err());
        Arc::make_mut(&mut bytes)[last] ^= 1;
        assert!(!Arc::ptr_eq(&bytes, &original));
        assert!(std::ptr::eq(cache.get(&bytes).unwrap(), palette));
        assert!(std::ptr::eq(cache.get(&original).unwrap(), palette));
    }

    #[test]
    #[ignore = "requires private Blender material capture"]
    fn blender_shader() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/skin");
        let rows = load(&std::fs::read(root.join("attributes.bin")).unwrap()).unwrap();
        let alt = Controls {
            perfusion: -0.8,
            pulse_amount: 0.1,
            bpm: 173.,
            oxygenated_mix: 0.,
            fps: 57.,
        };
        for (name, controls) in [("oracle.bin", Controls::default()), ("alternate.bin", alt)] {
            let oracle = std::fs::read(root.join(name)).unwrap();
            assert_eq!(oracle.len(), rows.len() * 16);
            let mut max = [0_f32; 4];
            for (sample, expected) in rows.iter().zip(oracle.chunks_exact(16)) {
                let surface = controls.shade(sample, 240.).unwrap();
                let [r, g, b] = surface.linear_rgb;
                let actual = [r, g, b, surface.roughness];
                let target = floats::<4>(expected);
                for i in 0..4 {
                    assert!(target[i].is_finite() && actual[i].is_finite());
                    max[i] = max[i].max((actual[i] - target[i]).abs());
                }
            }
            println!("{name} worst errors RGB and roughness {max:?}");
            assert!(max.iter().all(|&x| x < 1e-6));
        }
    }
}
