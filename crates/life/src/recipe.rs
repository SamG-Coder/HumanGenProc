//! Seeded editor choices, not population frequencies or anatomical predictions.
//! Each control has its own stable key so adding a field cannot shift the others.
use crate::hair::REGIONS;

#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    pub fat_percent: u32,
    pub muscle_gain: u32,
    pub beard: bool,
    pub beard_style: u8,
    pub beard_grain: u8,
    pub beard_pattern: u8,
    pub brow_style: u8,
    pub beard_step: u32,
    pub beard_days: u32,
    pub height_mm: f64,
    pub protein_g: u32,
    pub carbs_g: u32,
    pub fat_g: u32,
    pub diet_days: u32,
    pub walk_frame: u32,
    pub gaze: &'static str,
    pub cuts: Vec<(&'static str, f64)>,
}

fn pick(seed: u32, name: &str, choices: u32) -> u32 {
    let mut n = name.bytes().fold(seed ^ 0x811c9dc5, |n, b| {
        (n ^ u32::from(b)).wrapping_mul(0x01000193)
    });
    n ^= n >> 16;
    n = n.wrapping_mul(0x85ebca6b);
    n ^= n >> 13;
    n = n.wrapping_mul(0xc2b2ae35);
    n ^= n >> 16;
    ((u64::from(n) * u64::from(choices)) >> 32) as u32
}

const GAZES: [&str; 5] = [
    "eyes/left",
    "eyes/right",
    "eyes/up",
    "eyes/down",
    "eyes/converge",
];

/// Both sides share the same millimetre cap or both retain the source groom.
fn hair_key(name: &str) -> &str {
    name.strip_suffix(" L")
        .or_else(|| name.strip_suffix(" R"))
        .unwrap_or(name)
}

pub fn generate(seed: u32) -> Result<Recipe, &'static str> {
    if seed > 999_999 {
        return Err("Seed must be in 0..999999");
    }
    let cuts = REGIONS
        .iter()
        .filter_map(|r| {
            let key = hair_key(r.name);
            let max = if key == r.name {
                r.max_mm
            } else {
                REGIONS
                    .iter()
                    .filter(|other| hair_key(other.name) == key)
                    .fold(r.max_mm, |max, other| max.min(other.max_mm))
            };
            // Reserve the last slider position for Original (omit the cap).
            let steps = (max * 10.).ceil() as u32;
            let tenths = pick(seed, key, steps + 1);
            (tenths < steps).then_some((r.name, f64::from(tenths) / 10.))
        })
        .collect();
    let beard = pick(seed, "beard", 2) == 1;
    let beard_style = if beard {
        pick(seed, "beard.style", 6) as u8
    } else {
        0
    };
    let beard_step = match beard_style {
        0 => pick(seed, "cut", 11),
        4 => 12 + pick(seed, "beard.length", 37),
        _ => 18 + pick(seed, "beard.length", 97),
    };
    Ok(Recipe {
        fat_percent: 12 + pick(seed, "fat", 21),
        muscle_gain: pick(seed, "muscle.area", 31),
        beard,
        beard_step,
        beard_style,
        beard_pattern: pick(seed, "beard.pattern", 5) as u8,
        beard_grain: pick(seed, "beard.grain", 4) as u8,
        brow_style: pick(seed, "brow.style", 5) as u8,
        beard_days: pick(seed, "beard.days", 8),
        height_mm: f64::from(1625 + pick(seed, "height", 116) + pick(seed, "stature", 116)),
        // Editable arithmetic examples independent of body composition.
        protein_g: 90 + 10 * pick(seed, "diet.protein", 3),
        carbs_g: 200 + 25 * pick(seed, "diet.carbs", 3),
        fat_g: 60 + 10 * pick(seed, "diet.fat", 3),
        diet_days: 1 + pick(seed, "diet.days", 7),
        walk_frame: [1, 18, 35][pick(seed, "walk", 3) as usize],
        gaze: GAZES[pick(seed, "gaze", GAZES.len() as u32) as usize],
        cuts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn replay_vectors() {
        for (seed, body, diet, views, hair) in [
            (
                0,
                (22, true, 3, 5),
                (100, 225, 60, 2),
                (1730., 1, "eyes/right"),
                [7.4, 5.8, 2.4, 0.7, 15.0],
            ),
            (
                334,
                (14, false, 8, 6),
                (110, 250, 60, 1),
                (1687., 35, "eyes/up"),
                [1.2, 3.4, 1.9, 0.4, 9.7],
            ),
            (
                511,
                (17, true, 74, 0),
                (90, 200, 60, 1),
                (1797., 18, "eyes/left"),
                [2.9, 9.9, 0.2, 0.3, 30.9],
            ),
            (
                999_999,
                (25, true, 53, 3),
                (90, 250, 70, 6),
                (1767., 35, "eyes/right"),
                [2.4, 5.6, 3.0, 0.7, 17.8],
            ),
        ] {
            let r = generate(seed).unwrap();
            assert_eq!(r, generate(seed).unwrap());
            assert_eq!((r.fat_percent, r.beard, r.beard_step, r.beard_days), body);
            assert_eq!((r.protein_g, r.carbs_g, r.fat_g, r.diet_days), diet);
            assert_eq!((r.height_mm, r.walk_frame, r.gaze), views);
            let cuts: BTreeMap<_, _> = r.cuts.into_iter().collect();
            assert_eq!(
                [
                    "Brow L",
                    "Upper lashes L",
                    "Lower lashes L",
                    "Fine facial hair",
                    "Chest"
                ]
                .map(|name| cuts[name]),
                hair
            );
        }
    }

    #[test]
    fn generated_controls_are_supported() {
        assert!(generate(1_000_000).is_err());
        assert!(generate(u32::MAX).is_err());
        let mut gazes = BTreeSet::new();
        let mut original = BTreeSet::new();
        let mut trimmed = BTreeSet::new();
        for seed in 0..4096 {
            let r = generate(seed).unwrap();
            crate::fat::sample(r.fat_percent.into()).unwrap();
            crate::muscle::sample(r.walk_frame).unwrap();
            gazes.insert(r.gaze);
            crate::height::preview(r.height_mm).unwrap();
            assert!(r.beard_days <= 7 && r.beard_step <= if r.beard_style == 0 { 10 } else { 114 });
            crate::beard::limit_mm(f64::from(r.beard_step) / 2., r.beard_days).unwrap();
            assert!((1..=7).contains(&r.diet_days));
            crate::diet::simulate(
                r.protein_g.into(),
                r.carbs_g.into(),
                r.fat_g.into(),
                r.diet_days,
            )
            .unwrap();
            let cuts: BTreeMap<_, _> = r.cuts.iter().copied().collect();
            assert_eq!(cuts.len(), r.cuts.len());
            for region in REGIONS {
                if let Some(&cap) = cuts.get(region.name) {
                    assert!((0.0..=region.max_mm).contains(&cap));
                    trimmed.insert(region.name);
                } else {
                    original.insert(region.name);
                }
            }
            for pair in ["Brow", "Upper lashes", "Lower lashes"] {
                assert_eq!(
                    cuts.get(format!("{pair} L").as_str()),
                    cuts.get(format!("{pair} R").as_str())
                );
            }
        }
        assert_eq!(original.len(), REGIONS.len());
        assert_eq!(trimmed.len(), REGIONS.len());
        assert_eq!(gazes, BTreeSet::from(GAZES));
        let states = include_str!("../../assembly/src/states.json");
        for key in gazes {
            assert!(states.contains(&format!("\"{key}\"")));
        }
    }
}
