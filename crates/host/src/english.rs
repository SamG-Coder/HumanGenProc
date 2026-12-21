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
        [64, 68, 45, 51, 60, 60, 80, 61],
        [72, 78, -15, 32, 72, 51, 76, 8],
        [60, 68, 31, 35, 67, 38, 78, 15],
        [58, 59, 60, 40, 60, 40, 81, 41],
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
    // Lid contours, nasal profile, mouth, forehead and surface ageing.
    look.sculpt = [
        [
            -24, 21, 54, 23, 32, 24, 14, 17, -28, 36, 35, -26, 57, 56, 55, 48,
        ],
        [
            35, -16, -26, 15, -46, -27, 36, -19, 41, -31, 68, 18, 14, 54, 46, 21,
        ],
        [
            -27, -18, 28, -8, 46, -22, -22, 34, 26, 17, -14, -33, 26, 49, 42, 33,
        ],
        [
            17, 23, 29, 34, -15, 28, 22, -12, 18, -24, 43, 32, 44, 65, 34, 39,
        ],
        [
            -42, 36, 73, -12, 63, 36, -42, 47, -34, 51, 11, -46, 89, 78, 73, 78,
        ],
        [
            28, -12, 4, 13, 29, -26, 16, -21, 32, -18, 29, -39, 32, 52, 41, 33,
        ],
        [
            32, -17, -34, 12, -42, -38, 48, -36, 49, -39, 59, 46, 10, 36, 22, 16,
        ],
        [
            -14, 16, 43, 27, 12, 34, -9, 18, 8, 25, 6, 19, 49, 63, 59, 46,
        ],
        [
            -24, -5, 44, 17, 45, 21, -26, 35, -29, 32, 21, -43, 38, 59, 31, 41,
        ],
        [
            24, -18, -12, 29, -31, -28, 39, -14, 31, -17, 49, 29, 18, 44, 37, 24,
        ],
    ][index];
    look.pigment = hair;
    look.iris = iris;
    look.tone = tone;
    look.warmth = warmth;
    look.freckles = freckles;
    // Front and profile fits, in the same order as the portrait uniforms.
    // Face, jaw, chin, cheekbones, nose width and depth, brow and eye spacing.
    look.face = [
        [61, 46, 87, 12, 53, -49, -27, -31],
        [18, 71, 74, 38, -28, -78, 28, -4],
        [-6, 84, 17, -11, -53, -32, -42, -4],
        [77, 65, 92, 25, 27, -68, 33, -25],
        [47, 9, 60, 54, 63, -29, -39, -6],
        [28, -33, 89, 52, -13, -42, 21, -5],
        [-15, -4, -13, -17, -42, -84, 34, 9],
        [73, 49, 78, 46, 19, -53, -33, -25],
        [19, 66, 51, 3, 21, -61, -17, -17],
        [35, 9, 51, 52, -21, -69, 27, 6],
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
        (
            14,
            [-54, -86, -70, -41, -98, -93, -85, -65, -75, -91][index],
        ),
        (15, [14, 23, 8, 12, 9, 25, 32, 22, 8, 24][index]),
        (7, [-15, -44, 5, -27, 8, -24, -62, -22, -10, -52][index]),
        (20, chin),
        (
            22,
            mouth + [63, 20, -7, 39, -17, 79, -26, 51, 66, 12][index],
        ),
        (28, -34),
    ] {
        look.regions[slot] = value;
    }
    // Vary the front plane and ramus independently in profile.
    look.regions[1] = [14, -7, -18, 35, -28, 26, -36, 19, -6, 24][index];
    look.regions[19] = [33, 42, -28, 43, -33, -26, 9, 28, -16, -22][index];
    look.regions[3] = [-35, -71, -21, -54, -42, -69, -47, -32, -65, -49][index];
    look.regions[4] = [-53, -18, -42, -32, -64, -22, -39, -61, -28, -10][index];
    look.regions[5] = [62, 71, 44, 56, 28, 51, 85, 53, 35, 56][index];
    look.regions[23] = [54, 43, 33, 37, 78, 52, 30, 71, 30, 55][index];
    let (style, steps, texture) = [
        (2, 42, 2),
        (0, 0, 0),
        (0, 0, 0),
        (1, 80, 2),
        (0, 3, 0),
        (3, 37, 0),
        (0, 0, 0),
        (5, 68, 2),
        (4, 30, 1),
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
                    .chain(&look.sculpt)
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
