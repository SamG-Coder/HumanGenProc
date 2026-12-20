//! Discrete, independently evaluated Blender REST captures.
//! Regional volumes come from the earlier skin study (see docs/fat-step.md).

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// Empty selects the original assembly. Never overlay on motion or gaze.
    pub key: &'static str,
    /// Maximum point displacements from the 12% assembly, in millimetres.
    pub skin_mm: f64,
    pub envelope_mm: f64,
    pub left_margin_mm: f64,
    pub right_margin_mm: f64,
    pub moved_strands: u32,
    /// Modelled volume changes from the earlier 12% skin study, in litres.
    pub arm_gain_l: f64,
    pub leg_gain_l: f64,
    pub trunk_gain_l: f64,
    pub head_neck_gain_l: f64,
}

// UI summary rounded to micrometres and microlitres. Full precision stays
// in tools/fat/baseline.json and research/reference/PSN511-skin/distribution.csv.
// Columns follow their native surface and region ordering.
#[rustfmt::skip]
const ROWS: [(&str, [u32; 4], u32, [u32; 4]); 21] = [
    ("", [0, 0, 0, 0], 0, [0, 0, 0, 0]),
    ("fat/13", [2672, 100, 159, 2673], 204373, [107911, 285009, 698494, 15580]),
    ("fat/14", [5392, 209, 300, 5392], 204379, [218340, 576666, 1413283, 31442]),
    ("fat/15", [8159, 342, 448, 8159], 204379, [331375, 875208, 2144943, 47595]),
    ("fat/16", [10975, 542, 508, 10976], 204379, [447109, 1180880, 2894077, 64048]),
    ("fat/17", [13843, 602, 564, 13843], 204380, [565641, 1493940, 3661319, 80811]),
    ("fat/18", [16763, 669, 633, 16763], 204380, [687073, 1814659, 4447330, 97894]),
    ("fat/19", [19736, 742, 772, 19737], 204380, [811512, 2143320, 5252808, 115308]),
    ("fat/20", [22766, 853, 846, 22767], 204380, [939071, 2480223, 6078482, 133063]),
    ("fat/21", [25852, 936, 963, 25853], 204380, [1069870, 2825680, 6925122, 151171]),
    ("fat/22", [28998, 1065, 1016, 28999], 204380, [1204031, 3180021, 7793533, 169645]),
    ("fat/23", [32205, 1121, 1095, 32206], 204380, [1341688, 3543592, 8684566, 188497]),
    ("fat/24", [35475, 1191, 1183, 35476], 204380, [1482978, 3916758, 9599114, 207740]),
    ("fat/25", [38810, 1285, 1274, 38811], 204380, [1628046, 4299903, 10538119, 227388]),
    ("fat/26", [42211, 1377, 1368, 42213], 204380, [1777045, 4693433, 11502573, 247456]),
    ("fat/27", [45683, 1473, 1465, 45684], 204380, [1930138, 5097774, 12493525, 267959]),
    ("fat/28", [49226, 1575, 1560, 49228], 204380, [2087496, 5513378, 13512079, 288913]),
    ("fat/29", [52843, 1674, 1659, 52845], 204380, [2249298, 5940720, 14559402, 310336]),
    ("fat/30", [56536, 1780, 1764, 56539], 204380, [2415735, 6380306, 15636729, 332246]),
    ("fat/31", [60310, 1897, 1875, 60312], 204380, [2587010, 6832667, 16745366, 354660]),
    ("fat/32", [64165, 2017, 1994, 64168], 204380, [2763335, 7298367, 17886696, 377600]),
];

/// Resolve an exact integer setting. Unsupported values never select a nearby capture.
pub fn sample(percent: f64) -> Result<Sample, &'static str> {
    if !(12.0..=32.0).contains(&percent) || percent.fract() != 0.0 {
        return Err("Select a whole body fat percentage from 12 to 32.");
    }
    let (key, distances, moved_strands, gains) = ROWS[percent as usize - 12];
    let [envelope_mm, left_margin_mm, right_margin_mm, skin_mm] =
        distances.map(|v| f64::from(v) / 1_000.0);
    let [arm_gain_l, leg_gain_l, trunk_gain_l, head_neck_gain_l] =
        gains.map(|v| f64::from(v) / 1_000_000.0);
    Ok(Sample {
        key,
        skin_mm,
        envelope_mm,
        left_margin_mm,
        right_margin_mm,
        moved_strands,
        arm_gain_l,
        leg_gain_l,
        trunk_gain_l,
        head_neck_gain_l,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_before_indexing() {
        for percent in [
            11.99,
            13.5,
            32.01,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ] {
            assert!(sample(percent).is_err());
        }
        assert_eq!(ROWS[0], ("", [0; 4], 0, [0; 4]));
    }

    #[test]
    fn reproduce_skin_study() {
        let csv = include_str!("../../../research/reference/PSN511-skin/distribution.csv");
        assert_eq!(csv.lines().count(), 22);
        for (i, row) in csv.lines().skip(1).enumerate() {
            let values: Vec<f64> = row.split(',').map(|v| v.parse().unwrap()).collect();
            assert_eq!(values[0], (12 + i) as f64);
            let s = sample(values[0]).unwrap();
            let gains = [
                s.arm_gain_l,
                s.leg_gain_l,
                s.trunk_gain_l,
                s.head_neck_gain_l,
            ];
            for (actual, original) in gains.iter().zip(&values[3..7]) {
                assert!((actual - original).abs() <= 0.0000005);
            }
            assert!((gains.iter().sum::<f64>() - values[2] + 80.95298443497016).abs() < 0.0000021);
        }
    }

    #[test]
    fn compare_every_capture_with_blender_and_renderer_pins() {
        // Public ledgers use a fixed layout. Keep all text parsing outside runtime.
        let ledger = include_str!("../../../tools/fat/baseline.json");
        let pins = include_str!("../../assembly/src/states.json");
        for p in 13..=32 {
            let s = sample(f64::from(p)).unwrap();
            assert_eq!(s.key, format!("fat/{p}"));
            let row = ledger
                .split_once(&format!("\"{p}\": {{"))
                .unwrap()
                .1
                .split_once('}')
                .unwrap()
                .0;
            let sha = row
                .split_once("\"sha256\": \"")
                .unwrap()
                .1
                .split('"')
                .next()
                .unwrap();
            assert_eq!(sha.len(), 64);
            assert!(
                pins.lines()
                    .any(|line| line.contains(&format!("\"{}\"", s.key)) && line.contains(sha))
            );
            assert!(row.contains(&format!("\"moved_strands\": {},", s.moved_strands)));
            let raw = row
                .split_once("\"max_mm\": [")
                .unwrap()
                .1
                .split_once(']')
                .unwrap()
                .0;
            let actual = [
                s.envelope_mm,
                s.left_margin_mm,
                s.right_margin_mm,
                s.skin_mm,
            ];
            assert_eq!(raw.split(',').count(), actual.len());
            for (value, expected) in actual.into_iter().zip(raw.split(',')) {
                assert!((value - expected.trim().parse::<f64>().unwrap()).abs() <= 0.0005);
            }
        }
    }
}
