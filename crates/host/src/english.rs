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
    // Orbital scale, nose tip, lip height and lower jaw taper.
    look.contours = [
        [-36, 48, -33, 22],
        [34, -34, 23, -29],
        [-25, -43, -53, 37],
        [15, 23, 46, 43],
        [-54, 52, -61, -16],
        [44, -24, 32, -31],
        [52, -56, 58, -37],
        [-24, 32, 24, 31],
        [-43, 19, -43, 18],
        [33, -28, 31, -23],
    ][index];
    look.pigment = hair;
    look.iris = iris;
    look.tone = tone;
    look.warmth = warmth;
    look.freckles = freckles;
    // Front and profile fits, in the same order as the portrait uniforms.
    // Face, jaw, chin, cheekbones, nose width and depth, brow and eye spacing.
    look.face = [
        [54, 42, 68, 12, 53, -49, -27, -27],
        [-10, 62, 50, 38, -28, -78, 28, 4],
        [6, 79, 22, -6, -49, -41, -42, -14],
        [69, 62, 77, 25, 27, -68, 33, -18],
        [32, 23, 60, 54, 57, -37, -39, -6],
        [7, -21, 73, 52, -13, -49, 21, 12],
        [-19, 12, -7, -11, -36, -75, 34, 5],
        [58, 35, 67, 46, 19, -53, -33, -16],
        [19, 66, 51, 3, 21, -61, -17, -17],
        [27, 13, 36, 52, -21, -66, 27, 7],
    ][index];
    // Eye depth, tilt, outer brow, nasal bridge width and depth, cheek
    // fullness, jaw angle, chin projection, lip corners and oral projection.
    let traits = [
        [-42, -24, -28, 38, 24, 15, -25, 38, -33, -21],
        [6, 22, 26, -36, -27, -27, 44, 41, 4, -41],
        [-34, 34, -30, -18, 38, -54, 21, 18, -26, -46],
        [-7, -12, 44, 25, 13, 37, -38, 56, 12, -12],
        [-46, -34, -49, 34, 51, -41, -27, 4, -53, -24],
        [-26, 26, 42, -29, 32, -36, 27, 48, 16, 5],
        [26, -8, 22, -36, -39, 49, 18, -20, 21, -7],
        [-21, 23, -32, 39, -19, 51, -19, 49, -14, -32],
        [-29, -22, -24, 12, 21, -23, 16, 37, -41, -34],
        [17, 31, 29, -21, -24, 29, 38, 18, 14, -2],
    ][index];
    for (slot, value) in [9, 10, 11, 12, 13, 16, 18, 21, 26, 27]
        .into_iter()
        .zip(traits)
    {
        look.regions[slot] = value;
    }
    let (length, width, chin, mouth) = [
        (48, -28, 40, 10),
        (57, -18, 51, 20),
        (52, -25, 28, 4),
        (30, 4, 43, 34),
        (65, -19, 22, -7),
        (62, -31, 37, 18),
        (41, -13, 33, 36),
        (38, -9, 49, 11),
        (54, -18, 39, -3),
        (39, 6, 42, 26),
    ][index];
    for (slot, value) in [
        (0, length),
        (2, width),
        (14, [-35, -62, -39, -8, -85, -69, -60, -18, -56, -57][index]),
        (15, [14, 23, 8, 12, 9, 25, 32, 22, 8, 24][index]),
        (7, [-15, -44, 5, -27, 8, -24, -62, -22, -10, -52][index]),
        (20, chin),
        (
            22,
            mouth + [37, -10, -12, 32, -32, 56, -19, 35, 44, 5][index],
        ),
        (28, -34),
    ] {
        look.regions[slot] = value;
    }
    look.regions[3] = [-35, -71, -21, -54, -42, -69, -47, -32, -65, -49][index];
    look.regions[4] = [-53, -18, -42, -32, -64, -22, -39, -61, -28, -10][index];
    look.regions[5] = [62, 71, 44, 56, 28, 51, 85, 53, 35, 56][index];
    look.regions[23] = [48, 35, 60, 28, 56, 23, 15, 35, 59, 18][index];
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
                    .chain(&look.contours)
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
