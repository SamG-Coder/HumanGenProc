//! Short-term beard regrowth along the three original Blender guide banks.
//! See docs/beard-step.md for evidence, units and the visual ceiling.

/// Average beard elongation reported by the ATSDR Hair Analysis Panel, section 2.4.
pub const MM_PER_DAY: f64 = 0.38;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub guides: usize,
    pub mean_mm: f64,
    pub max_mm: f64,
    pub limit_mm: f64,
    pub source_mean_mm: f64,
}

/// Elapsed days since this cut. Reapply to the original uncut curves each time.
pub fn limit_mm(trim_mm: f64, days: u32) -> Result<f64, &'static str> {
    if !trim_mm.is_finite() || trim_mm < 0.0 {
        return Err("Trim length must be a finite nonnegative distance in mm");
    }
    Ok(trim_mm + f64::from(days) * MM_PER_DAY)
}

/// Supply one original arc length per retained strand in the named bank.
/// Shorter guides can recover to their source length but never extend past it.
pub fn simulate(
    region: &str,
    lengths_mm: &[f64],
    trim_mm: f64,
    days: u32,
) -> Result<Report, &'static str> {
    let capacity = match region {
        "Cheeks" => 3067,
        "Jaw and chin" => 2636,
        "Upper lip" => 280,
        _ => return Err("Unknown beard region"),
    };
    if lengths_mm.is_empty() || lengths_mm.len() > capacity {
        return Err("Expected a nonempty subset of the source beard bank");
    }
    let limit_mm = limit_mm(trim_mm, days)?;
    let mut source = 0.;
    let mut sum = 0.;
    let mut max_mm: f64 = 0.;
    for &length in lengths_mm {
        if !length.is_finite() || length <= 0. {
            return Err("Invalid source guide length");
        }
        let clipped = length.min(limit_mm);
        sum += clipped;
        source += length;
        max_mm = max_mm.max(clipped);
    }
    if !source.is_finite() {
        return Err("Source arc lengths overflowed");
    }
    let guides = lengths_mm.len();
    Ok(Report {
        guides,
        mean_mm: sum / guides as f64,
        max_mm,
        limit_mm,
        source_mean_mm: source / guides as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shave_and_recover_each_original_tip_independently() {
        let lengths = [0.2, 1.0, 3.0];
        let run = |days| simulate("Cheeks", &lengths, 0., days).unwrap();
        assert_eq!(run(0).max_mm, 0.);
        assert!((run(1).mean_mm - 0.32).abs() < 1e-12);
        assert_eq!(run(8).mean_mm, run(0).source_mean_mm);
        assert_eq!(run(u32::MAX).max_mm, 3.);
        assert_eq!(simulate("Upper lip", &lengths, 1., 0).unwrap().max_mm, 1.);
    }

    #[test]
    fn refuse_wrong_regions_or_damaged_lengths() {
        assert!(simulate("Chest", &[1.], 1., 1).is_err());
        assert!(simulate("Upper lip", &[1.; 281], 1., 1).is_err());
        assert!(simulate("Cheeks", &[], 1., 1).is_err());
        for bad in [f64::NAN, f64::INFINITY, -1.] {
            assert!(limit_mm(bad, 1).is_err());
            assert!(simulate("Jaw and chin", &[bad], 1., 1).is_err());
        }
    }
}
