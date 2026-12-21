//! Editable design studies after the ten White English 1300s reference sheets.
//! Values are slider settings, never demographic measurements. Separate replay
//! keeps the original seed, historical design and neutral reference distinct.
use crate::identity::Identity;
use human_life::recipe::{self, Recipe};

pub const SEEDS: [u32; 10] = [
    106826, 23752, 153783, 154006, 94843, 146931, 163795, 75423, 186807, 187175,
];

pub fn design(index: usize) -> (Identity, Recipe) {
    let seed = SEEDS[index];
    let mut body = recipe::generate(seed).expect("validated design seed");
    let mut look = Identity::seeded(Some(seed));
    // Haircut, hair colour, eye colour, brightness, warmth and freckling.
    let (cut, hair, iris, tone, warmth, freckles) = [
        (3, 2, 4, 54, -53, 29),
        (9, 3, 1, 92, -62, 76),
        (2, 3, 2, 76, -71, 45),
        (3, 2, 1, 64, -56, 18),
        (2, 6, 2, 66, -55, 38),
        (10, 2, 3, 62, -61, 27),
        (6, 4, 2, 87, -69, 34),
        (10, 3, 1, 69, -47, 60),
        (9, 2, 5, 63, -64, 21),
        (10, 5, 3, 73, -49, 44),
    ][index];
    look.haircut = cut;
    look.scalp_profile = [2, 5, 0, 3, 5, 4, 6, 4, 5, 4][index];
    // Eye line, lower face, jaw angle, chin height and four skin controls.
    look.detail = [
        [64, 68, 45, 28, 60, 60, 80, 61],
        [72, 78, -15, 32, 72, 51, 76, 8],
        [60, 68, 31, 35, 67, 38, 78, 15],
        [58, 59, 60, 19, 60, 40, 81, 41],
        [53, 70, -24, 35, 50, 51, 84, 90],
        [55, 69, -34, 17, 75, 30, 76, 30],
        [43, 36, -29, 24, 72, 54, 68, 3],
        [62, 66, 52, 34, 70, 76, 70, 46],
        [60, 68, 7, 24, 57, 27, 85, 30],
        [60, 70, 39, 23, 74, 49, 72, 11],
    ][index];
    look.pigment = hair;
    look.iris = iris;
    look.tone = tone;
    look.warmth = warmth;
    look.freckles = freckles;
    // Front and profile fits, in the same order as the portrait uniforms.
    look.face = [
        [12, 25, 26, 22, 18, -25, 9, -8],
        [-12, 24, 33, 24, -24, -46, 11, 2],
        [3, 43, 12, 13, -17, -34, -14, -14],
        [28, 38, 19, 14, 11, -30, 12, 9],
        [1, 35, 40, 27, 35, -21, -24, 4],
        [-14, 7, 36, 37, -6, -17, 15, 14],
        [-18, 32, 18, 9, -4, -41, 17, 1],
        [11, 28, 13, 34, 7, -35, -17, 13],
        [-5, 23, 28, 20, 2, -29, 5, -12],
        [21, 37, 20, 39, -8, -37, 21, 6],
    ][index];
    // Adjust chin projection and spacing independently of nose length.
    look.face[2] += [35, 14, 6, 51, 13, 29, -19, 45, 17, 18][index];
    look.face[0] += [26, 18, 4, 23, 29, 32, 0, 34, 26, 7][index];
    look.face[7] -= [17, 3, 0, 23, 4, 9, -3, 25, 3, 4][index];
    look.face[5] -= [19, 15, 10, 22, 18, 19, 9, 23, 16, 14][index];
    // Preserve the individual secondary features at reduced amplitude.
    for v in &mut look.regions {
        *v /= 3;
    }
    let (length, width, slope, chin, mouth) = [
        (48, -28, 41, 40, 10),
        (57, -18, 53, 51, 20),
        (52, -25, 24, 28, 4),
        (30, 4, 45, 43, 34),
        (65, -19, 25, 22, -7),
        (62, -31, 42, 37, 18),
        (41, -13, 64, 33, 36),
        (38, -9, 49, 49, 11),
        (54, -18, 31, 39, -3),
        (39, 6, 38, 42, 26),
    ][index];
    for (slot, value) in [
        (0, length),
        (2, width),
        (3, -40),
        (4, -44),
        (14, [-35, -62, -39, -8, -85, -69, -60, -18, -56, -57][index]),
        (15, [14, 23, 8, 12, 9, 25, 32, 22, 8, 24][index]),
        (5, slope),
        (7, -18),
        (20, chin),
        (21, chin / 2),
        (
            22,
            mouth + [37, -10, -12, 32, -32, 56, -19, 35, 44, 5][index],
        ),
        (27, -24),
        (28, -34),
    ] {
        look.regions[slot] = value;
    }
    let (style, steps, texture) = [
        (2, 34, 2),
        (0, 0, 0),
        (0, 0, 0),
        (1, 78, 2),
        (0, 3, 0),
        (3, 29, 0),
        (0, 0, 0),
        (5, 62, 2),
        (4, 28, 1),
        (0, 2, 0),
    ][index];
    body.beard = steps > 0;
    body.beard_style = style;
    body.beard_step = steps;
    body.beard_grain = texture;
    body.beard_pattern = 0;
    body.beard_days = 0;
    body.brow_style = [1, 3, 1, 1, 1, 3, 2, 1, 3, 1][index];
    body.cuts.retain(|(name, _)| !name.starts_with("Brow "));
    (look, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_presets_replay_separately_from_the_source_seeds() {
        for (i, &seed) in SEEDS.iter().enumerate() {
            let (look, body) = design(i);
            assert_eq!((look, body.clone()), design(i));
            assert_ne!(look, Identity::seeded(Some(seed)));
            assert!(!SEEDS[..i].contains(&seed));
            assert!(
                look.face
                    .iter()
                    .chain(&look.regions)
                    .chain(&look.detail)
                    .all(|v| (-100..=100).contains(v))
            );
            assert!(look.detail[4..].iter().all(|v| *v >= 0));
            let key = human_life::fat::sample(body.fat_percent.into())
                .unwrap()
                .key;
            crate::design::Settings::new(Some(&body), key, 8.).unwrap();
        }
    }
}
