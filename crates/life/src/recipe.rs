//! Seeded editor choices, not population frequencies or anatomical predictions.
//! Each control has its own stable key so adding a field cannot shift the others.
use crate::hair::REGIONS;

#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    pub fat_percent: u32,
    pub beard: bool,
    pub beard_step: u32,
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

pub fn generate(seed: u32) -> Result<Recipe, &'static str> {
    if seed > 999_999 {
        return Err("Seed must be in 0..999999");
    }
    let cuts = REGIONS
        .iter()
        .filter_map(|r| {
            // Keep the small periocular and vellus banks untouched by automatic trims.
            if r.name.contains("lashes")
                || r.name.starts_with("Brow")
                || r.name == "Fine facial hair"
            {
                return None;
            }
            let steps = (r.max_mm * 10.).ceil() as u32;
            let tenths = pick(seed, r.name, steps + 1);
            (tenths < steps).then_some((r.name, f64::from(tenths) / 10.))
        })
        .collect();
    Ok(Recipe {
        fat_percent: 12 + pick(seed, "fat", 21),
        beard: pick(seed, "beard", 2) == 1,
        beard_step: pick(seed, "cut", 11),
        cuts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deterministic_and_bounded() {
        assert!(generate(1_000_000).is_err());
        for seed in [0, 334, 511, 999_999] {
            let recipe = generate(seed).unwrap();
            assert_eq!(recipe, generate(seed).unwrap());
            assert_ne!(recipe, generate(seed ^ 1).unwrap());
            assert!(crate::fat::sample(recipe.fat_percent.into()).is_ok());
            for (name, cap) in recipe.cuts {
                assert!(!name.contains("lashes") && !name.starts_with("Brow"));
                assert!(
                    REGIONS
                        .iter()
                        .any(|r| r.name == name && (0.0..=r.max_mm).contains(&cap))
                );
            }
        }
    }
}
