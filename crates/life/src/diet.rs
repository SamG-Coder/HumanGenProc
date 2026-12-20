//! Label-energy ledger. See docs/diet-step.md for units and exclusions.
//! No expenditure, tissue or weight predictions enter this calculation.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Energy {
    pub kcal_per_day: f64,
    pub total_kcal: f64,
}

/// Daily input modes are exclusive to prevent counting the same meal twice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Intake {
    LabelKcal(f64),
    Macros {
        protein_g: f64,
        /// By weight, excluding polyols and fibre.
        available_carbs_g: f64,
        fat_g: f64,
    },
}

fn validate(value: f64, error: &'static str) -> Result<f64, &'static str> {
    if value.is_finite() && value >= 0.0 {
        Ok(value)
    } else {
        Err(error)
    }
}

impl Intake {
    pub fn over(self, days: u32) -> Result<Energy, &'static str> {
        if days == 0 {
            return Err("Duration must be at least one day");
        }
        let kcal_per_day = match self {
            Self::LabelKcal(kcal) => validate(kcal, "Invalid daily kcal")?,
            Self::Macros {
                protein_g,
                available_carbs_g,
                fat_g,
            } => {
                // UK nutrition label factors, Annex XIV. All amounts are grams per day.
                4.0 * validate(protein_g, "Invalid daily protein (g)")?
                    + 4.0 * validate(available_carbs_g, "Invalid daily carbohydrate (g)")?
                    + 9.0 * validate(fat_g, "Invalid daily fat (g)")?
            }
        };
        Ok(Energy {
            kcal_per_day,
            total_kcal: validate(
                kcal_per_day * f64::from(days),
                "Energy total overflow (kcal)",
            )?,
        })
    }
}

/// Daily amounts are in grams as declared by weight, excluding fibre and polyols.
pub fn simulate(
    protein_g: f64,
    available_carbs_g: f64,
    fat_g: f64,
    days: u32,
) -> Result<Energy, &'static str> {
    Intake::Macros {
        protein_g,
        available_carbs_g,
        fat_g,
    }
    .over(days)
}

/// Day offsets from the character's diet history start, starting at zero.
/// Copy the ledger to preserve a checkpoint before trying a change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ledger {
    next_day: u32,
    total_kcal: f64,
}

impl Ledger {
    pub fn next_day(&self) -> u32 {
        self.next_day
    }

    pub fn total_kcal(&self) -> f64 {
        self.total_kcal
    }

    /// Append [start_day, start_day + days). On error the ledger stays unchanged.
    pub fn append(
        &mut self,
        start_day: u32,
        days: u32,
        intake: Intake,
    ) -> Result<Energy, &'static str> {
        match start_day.cmp(&self.next_day) {
            std::cmp::Ordering::Less => return Err("Overlapping diet interval"),
            std::cmp::Ordering::Greater => return Err("Missing diet interval"),
            std::cmp::Ordering::Equal => {}
        }
        let next_day = start_day.checked_add(days).ok_or("Diet day overflow")?;
        let entry = intake.over(days)?;
        let total_kcal = validate(
            self.total_kcal + entry.total_kcal,
            "Diet history overflow (kcal)",
        )?;
        *self = Self {
            next_day,
            total_kcal,
        };
        Ok(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_factors_and_reference_week() {
        assert_eq!(simulate(1., 0., 0., 1).unwrap().total_kcal, 4.);
        assert_eq!(simulate(0., 1., 0., 1).unwrap().total_kcal, 4.);
        assert_eq!(simulate(0., 0., 1., 1).unwrap().total_kcal, 9.);
        let week = simulate(100., 200., 60., 7).unwrap();
        assert_eq!(week.kcal_per_day, 1740.);
        assert_eq!(week.total_kcal, 12180.);
        assert_eq!(Intake::LabelKcal(1740.).over(7).unwrap(), week);
    }

    #[test]
    fn reject_bad_values_before_summing() {
        for bad in [-0.1, f64::INFINITY, f64::NEG_INFINITY, f64::NAN, f64::MAX] {
            assert!(simulate(bad, 100., 20., 2).is_err());
            assert!(simulate(100., bad, 20., 2).is_err());
            assert!(simulate(100., 100., bad, 2).is_err());
            assert!(Intake::LabelKcal(bad).over(2).is_err());
        }
        assert!(simulate(1., 2., 3., 0).is_err());
    }

    #[test]
    fn interval_validation_and_replay() {
        let mut history = Ledger::default();
        history.append(0, 7, Intake::LabelKcal(2000.)).unwrap();
        let mut saved = history;
        let next = Intake::Macros {
            protein_g: 100.,
            available_carbs_g: 200.,
            fat_g: 60.,
        };
        assert!(history.append(6, 2, next).is_err());
        assert!(history.append(8, 2, next).is_err());
        assert!(history.append(7, u32::MAX, next).is_err());
        assert!(history.append(7, 1, Intake::LabelKcal(-1.)).is_err());
        assert_eq!(history, saved);
        history.append(7, 2, next).unwrap();
        assert_eq!(history.total_kcal(), 17480.);
        assert_eq!(history.next_day(), 9);
        saved.append(7, 2, next).unwrap();
        assert_eq!(history, saved);
    }

    #[test]
    fn overflow_leaves_checkpoint_intact() {
        let mut history = Ledger::default();
        history.append(0, 1, Intake::LabelKcal(f64::MAX)).unwrap();
        let saved = history;
        assert!(history.append(1, 1, Intake::LabelKcal(f64::MAX)).is_err());
        assert_eq!(history, saved);
    }
}
