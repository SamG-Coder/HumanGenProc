//! Editable values shared by seed replay, the inspector and JSON export.
use human_life::{diet, fat, hair::REGIONS, height, recipe::Recipe};
use serde_json::{Value, json};

pub(crate) const REFERENCE_CM: f64 = height::REFERENCE_MM / 10.;
pub(crate) const DEFAULT_DIET: [f64; 4] = [100., 250., 80., 1.];

pub(crate) fn diet_energy(
    [protein, carbs, fat, days]: [f64; 4],
) -> Result<diet::Energy, &'static str> {
    if days.fract() != 0. || !(1.0..=f64::from(u32::MAX)).contains(&days) {
        return Err("Day count out of range.");
    }
    diet::simulate(protein, carbs, fat, days as u32)
}

/// The original 12% assembly has no delta. Only accept the canonical keys
/// returned by the same table the slider uses to request a capture.
pub(crate) fn fat_percent(key: &str) -> Result<u32, &'static str> {
    (12..=32)
        .find(|&p| fat::sample(f64::from(p)).is_ok_and(|sample| sample.key == key))
        .ok_or("Unknown composition preset.")
}

pub(crate) fn original(index: usize) -> f64 {
    (REGIONS[index].max_mm * 10.).ceil() / 10.
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Groom {
    // The renderer consumes these in source order, independent of the
    // anatomical groups and selected region in the inspector.
    pub limits: [f64; REGIONS.len()],
    pub enabled: bool,
    pub trim: f64,
    pub days: u32,
}

impl Groom {
    pub fn original(beard_max: f64) -> Self {
        Self {
            limits: std::array::from_fn(original),
            enabled: false,
            trim: beard_max,
            days: 0,
        }
    }

    pub fn trimmed(&self) -> usize {
        (0..REGIONS.len())
            .filter(|&i| self.limits[i] != original(i))
            .count()
    }

    pub fn restrict_beard(&mut self, max: f64) {
        self.enabled &= max > 0.;
        self.trim = self.trim.min(max);
    }
}

pub(crate) struct Settings {
    pub fat: u32,
    pub height_cm: f64,
    pub diet: [f64; 4],
    pub groom: Groom,
}

impl Settings {
    pub fn new(recipe: Option<&Recipe>, key: &str, beard_max: f64) -> Result<Self, &'static str> {
        let mut settings = Self {
            fat: fat_percent(key)?,
            height_cm: REFERENCE_CM,
            diet: DEFAULT_DIET,
            groom: Groom::original(beard_max),
        };
        let Some(recipe) = recipe else {
            return Ok(settings);
        };
        settings.height_cm = recipe.height_mm / 10.;
        settings.diet = [
            recipe.protein_g,
            recipe.carbs_g,
            recipe.fat_g,
            recipe.diet_days,
        ]
        .map(f64::from);
        let groom = &mut settings.groom;
        for &(name, mm) in &recipe.cuts {
            let i = REGIONS
                .iter()
                .position(|r| r.name == name)
                .ok_or("Unknown hair region.")?;
            if !(0.0..=original(i)).contains(&mm) {
                return Err("Invalid regional length.");
            }
            groom.limits[i] = mm;
        }
        if recipe.beard_days > 365 {
            return Err("Beard day count out of range.");
        }
        groom.enabled = recipe.beard;
        groom.trim = f64::from(recipe.beard_step) / 2.;
        groom.days = recipe.beard_days;
        groom.restrict_beard(beard_max);
        Ok(settings)
    }

    pub fn snapshot(&self) -> (Value, Value) {
        let [protein, carbs, fat, days] = self.diet;
        let groom = &self.groom;
        let cuts: Vec<_> = REGIONS
            .iter()
            .zip(groom.limits)
            .map(|(r, mm)| (r.name, mm))
            .collect();
        (
            json!({
                "fat": self.fat,
                "protein": protein,
                "carbs": carbs,
                "dietFat": fat,
                "days": days as u32,
                "heightCm": self.height_cm,
            }),
            json!({
                "cuts": cuts,
                "beard": groom.enabled,
                "step": (groom.trim * 2.) as u32,
                "beardDays": groom.days,
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composition_uses_only_reviewed_rest_keys() {
        for p in 12..=32 {
            let key = fat::sample(f64::from(p)).unwrap().key;
            assert_eq!(fat_percent(key), Ok(p));
        }
        for key in ["fat/12", "fat/13.0", "fat/33", "motion/18", "eyes/up"] {
            assert!(fat_percent(key).is_err());
        }
    }

    #[test]
    fn seeded_settings_retain_source_order_and_disabled_beard_on_replay() {
        let r = human_life::recipe::generate(334).unwrap();
        let mut settings = Settings::new(Some(&r), "fat/14", 8.5).unwrap();
        assert_eq!(settings.groom.trimmed(), r.cuts.len());
        let (controls, groom) = settings.snapshot();
        assert_eq!(
            controls,
            json!({"fat":14,"heightCm":175.8,"protein":110.0,
            "carbs":250.0,"dietFat":60.0,"days":1})
        );
        assert_eq!(groom["beard"], false);
        assert_eq!(groom["step"], 8);
        assert_eq!(groom["beardDays"], 6);
        assert_eq!(groom["cuts"].as_array().unwrap().len(), REGIONS.len());
        assert_eq!(groom["cuts"][3], json!(["Chest", 9.7]));
        settings.fat = fat_percent("fat/32").unwrap();
        assert_eq!(settings.snapshot().1, groom);
        settings.groom.enabled = true;
        settings.groom.restrict_beard(0.);
        assert!(!settings.groom.enabled);
        assert_eq!(settings.groom.trim, 0.);
    }

    #[test]
    fn original_defaults_and_invalid_edits() {
        let settings = Settings::new(None, "", 8.5).unwrap();
        assert_eq!(settings.height_cm, REFERENCE_CM);
        assert_eq!(settings.groom.trimmed(), 0);
        assert_eq!(settings.snapshot().1["cuts"][3], json!(["Chest", 34.5]));
        assert_eq!(diet_energy(settings.diet).unwrap().kcal_per_day, 2120.);
        for days in [0., 1.5, 4294967296., f64::NAN] {
            assert!(diet_energy([100., 250., 80., days]).is_err());
        }
        let mut recipe = human_life::recipe::generate(0).unwrap();
        recipe.beard_days = 366;
        assert!(Settings::new(Some(&recipe), "fat/22", 8.5).is_err());
        recipe.beard_days = 0;
        recipe.cuts = vec![("Chest", -1.)];
        assert!(Settings::new(Some(&recipe), "fat/22", 8.5).is_err());
    }
}
