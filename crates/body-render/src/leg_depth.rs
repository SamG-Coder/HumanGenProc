//! Orthographic leg measurements, in the millimetre coordinate system of
//! the source scene. Each channel stores one signed value per 1 mm ray.
//! A missing ray must never turn into a zero gap.
mod view;
pub use view::{Analysis, PANELS};

pub const WIDTH: usize = 464;
pub const HEIGHT: usize = 1000;
pub const TOP: f32 = 972.;
pub const PIXELS: usize = WIDTH * HEIGHT;
pub const CHANNELS: usize = 7;
pub const BYTES: usize = CHANNELS * PIXELS * 2;
pub const MISSING: i16 = i16::MIN;
pub const SCALE: f32 = 16.;

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub enum Channel {
    Bone,
    Muscle,
    Skin,
    Nearest,
    Travel,
    Fat,
    Thickness,
}

/// Depth and the attributes of the front triangle share the same sample.
/// Storage is planar, with the high and low bytes of horizontal differences
/// separated before applying the existing capture codec. Restart each row.
pub struct Maps(Vec<i16>);

impl Maps {
    pub fn decode(buffer: &[u8]) -> Result<Self, String> {
        if buffer.len() != BYTES {
            return Err("Unexpected depth field length".into());
        }
        let (lo, hi) = buffer.split_at(BYTES / 2);
        let mut values = Vec::with_capacity(lo.len());
        for (a, b) in lo.chunks_exact(WIDTH).zip(hi.chunks_exact(WIDTH)) {
            let mut p = 0i16;
            for (&l, &h) in a.iter().zip(b) {
                p = p.wrapping_add(i16::from_le_bytes([l, h]));
                values.push(p);
            }
        }
        Ok(Self(values))
    }

    pub fn sample(&self, channel: Channel, pixel: usize) -> Option<f32> {
        if pixel >= PIXELS {
            return None;
        }
        let v = self.0[channel as usize * PIXELS + pixel];
        (v != MISSING).then_some(v as f32 / SCALE)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn encode(planes: [&[i16]; CHANNELS]) -> Vec<u8> {
    let mut buffer = vec![0; BYTES];
    let (lo, hi) = buffer.split_at_mut(BYTES / 2);
    for (k, plane) in planes.into_iter().enumerate() {
        assert_eq!(plane.len(), PIXELS);
        for (row, line) in plane.chunks_exact(WIDTH).enumerate() {
            let start = k * PIXELS + row * WIDTH;
            let mut prev = 0i16;
            for (i, &v) in line.iter().enumerate() {
                [lo[start + i], hi[start + i]] = v.wrapping_sub(prev).to_le_bytes();
                prev = v;
            }
        }
    }
    buffer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_hit_is_distinct_from_zero_even_at_a_row_boundary() {
        let mut a = vec![MISSING; PIXELS];
        a[WIDTH - 1] = 127;
        a[WIDTH] = -23;
        a[WIDTH + 1] = 0;
        let b = vec![32; PIXELS];
        let bytes = encode([&a, &b, &a, &b, &a, &b, &a]);
        assert!(Maps::decode(&bytes[1..]).is_err());
        let maps = Maps::decode(&bytes).unwrap();
        assert_eq!(maps.sample(Channel::Bone, 0), None);
        assert_eq!(maps.sample(Channel::Muscle, 0), Some(2.));
        assert_eq!(maps.sample(Channel::Thickness, WIDTH), Some(-23. / SCALE));
        assert_eq!(maps.sample(Channel::Skin, WIDTH + 1), Some(0.));
        assert_eq!(maps.sample(Channel::Skin, PIXELS), None);
    }
}
