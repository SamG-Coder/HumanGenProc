//! Seeded design controls. These are artistic variations on one fitted
//! reference, not measurements or predictions about another individual.
use serde::Serialize;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    /// Eight signed percentages in the same order as the portrait uniforms.
    pub face: [i8; 8],
    pub sculpt: [i8; 16],
    pub contours: [i8; 4],
    pub detail: [i8; 8],
    pub regions: [i8; 32],
    pub tone: i8,
    pub warmth: i8,
    pub freckles: u8,
    pub iris: u8,
    pub haircut: u8,
    pub scalp_profile: u8,
    pub pigment: u8,
    pub knit: u8,
    pub dye: u8,
}

pub const IRIS: [&str; 6] = ["Original", "Blue", "Grey", "Green", "Hazel", "Brown"];
pub const HAIR: [&str; 7] = [
    "Original", "Black", "Chestnut", "Auburn", "Sandy", "Blond", "Silver",
];
pub const DYE: [&str; 6] = ["Ink", "Graphite", "Forest", "Marine", "Wine", "Slate"];
pub const CUTS: [&str; 12] = [
    "Bare", "Buzz", "Crop", "Swept", "Crew", "Fade", "Curtains", "Slick", "Quiff", "Fringe",
    "Curls", "Hawk",
];
pub const PATTERNS: [&str; 3] = ["Classic", "Sport", "Stripe"];

// Independent integer streams so extending a palette or inserting an option
// cannot change the facial geometry of an existing seed.
fn sample(seed: u32, channel: u32) -> u32 {
    let mut v = seed ^ channel.wrapping_mul(0x9e3779b9);
    v = (v ^ (v >> 16)).wrapping_mul(0x7feb352d);
    v = (v ^ (v >> 15)).wrapping_mul(0x846ca68b);
    v ^ (v >> 16)
}

impl Identity {
    pub fn seeded(seed: Option<u32>) -> Self {
        let Some(n) = seed else {
            return Self::default();
        };
        let pick = |k: u32, choices: usize| (sample(n, k) % choices as u32) as u8;
        Self {
            face: Self::portrait(n),
            sculpt: Self::sculpt(n),
            contours: Self::contours(n),
            detail: Self::details(n),
            regions: Self::regions(n),
            tone: pick(9, 111) as i8 - 55,
            warmth: pick(10, 121) as i8 - 60,
            freckles: pick(11, 75),
            iris: pick(12, IRIS.len()),
            scalp_profile: 0,
            haircut: pick(13, CUTS.len()),
            pigment: pick(14, HAIR.len()),
            knit: pick(15, PATTERNS.len()),
            dye: pick(16, DYE.len()),
        }
    }

    // Independent of the existing face, groom and colour channels.
    pub fn regions(seed: u32) -> [i8; 32] {
        std::array::from_fn(|i| {
            let v = ((sample(seed, 32 + i as u32) % 181) as i32 - 90) as i8;
            if (24..=26).contains(&i) { v / 2 } else { v }
        })
    }

    pub fn sculpt(seed: u32) -> [i8; 16] {
        std::array::from_fn(|i| {
            let value = sample(seed, 80 + i as u32);
            if i < 12 {
                ((value % 141) as i32 - 70) as i8
            } else {
                (value % 86) as i8
            }
        })
    }

    pub fn contours(seed: u32) -> [i8; 4] {
        std::array::from_fn(|i| ((sample(seed, 72 + i as u32) % 151) as i32 - 75) as i8)
    }

    pub fn details(seed: u32) -> [i8; 8] {
        std::array::from_fn(|i| {
            let n = sample(seed, 64 + i as u32);
            if i < 4 {
                ((n % 131) as i32 - 65) as i8
            } else {
                (n % 81) as i8
            }
        })
    }

    pub fn portrait(seed: u32) -> [i8; 8] {
        std::array::from_fn(|i| ((sample(seed, i as u32 + 1) % 181) as i32 - 90) as i8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_and_seeds_are_distinct_and_repeatable() {
        assert_eq!(Identity::seeded(None), Identity::default());
        let first = Identity::seeded(Some(0));
        assert_ne!(first, Identity::default());
        assert_eq!(first.face, Identity::portrait(0));
        assert_ne!(first.face, Identity::portrait(999999));
        let mut choices = [0u32; 5];
        for seed in 0..1000 {
            let a = Identity::seeded(Some(seed));
            assert!(a.sculpt[..12].iter().all(|x| (-70..=70).contains(x)));
            assert!(a.sculpt[12..].iter().all(|x| (0..=85).contains(x)));
            assert!(a.regions.iter().all(|x| (-90..=90).contains(x)));
            assert!(a.face.iter().all(|x| (-90..=90).contains(x)));
            for (i, v) in [a.iris, a.haircut, a.pigment, a.knit, a.dye]
                .iter()
                .enumerate()
            {
                choices[i] |= 1 << v;
            }
        }
        assert_eq!(choices, [63, (1 << CUTS.len()) - 1, 127, 7, 63]);
    }
}

#[cfg(any(target_arch = "wasm32", feature = "native-exterior"))]
mod appearance;
