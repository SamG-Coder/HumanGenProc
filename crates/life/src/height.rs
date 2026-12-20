//! Locked-proportion measurements of the frame 240 REST assembly.
//! See docs/height-step.md for the source hashes and measurement protocol.

/// World-space Z of the lowest vertex of the outer skin, in Blender study mm.
pub const SOLE_MM: f64 = -12.34765911102295;
/// Static scalp-to-sole span. This excludes hair and retains the source foot pose.
pub const REFERENCE_MM: f64 = 1721.044189453125 - SOLE_MM;
/// Health Survey for England 2024, mean male height. Optional comparison only.
pub const ENGLAND_2024_MM: f64 = 1758.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Preview {
    pub scale: f64,
    pub left_thigh_mm: f64,
    pub right_thigh_mm: f64,
    pub left_shank_mm: f64,
    pub right_shank_mm: f64,
}

/// Apply one geometric ratio to four measured armature spans. No prediction
/// of body mass, age, limb allometry or actual skeletal growth is implied.
pub fn preview(target_mm: f64) -> Result<Preview, &'static str> {
    let scale = target_mm / REFERENCE_MM;
    if !scale.is_normal() || scale <= 0.0 {
        return Err("Height must yield a positive finite scale");
    }
    Ok(Preview {
        scale,
        left_thigh_mm: 425.97545296683757 * scale,
        right_thigh_mm: 428.5489241532926 * scale,
        left_shank_mm: 421.6924721101459 * scale,
        right_shank_mm: 420.3823215818692 * scale,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_pose_matches_independently_archived_rig_nodes() {
        let p = preview(REFERENCE_MM).unwrap();
        assert_eq!(p.scale, 1.0);
        let nodes = include_str!("../../../research/reference/PSN511-motion/checks/nodes.csv");
        for (name, span) in [
            ("Femur - left", p.left_thigh_mm),
            ("Femur - right", p.right_thigh_mm),
            ("Tibia - left", p.left_shank_mm),
            ("Tibia - right", p.right_shank_mm),
        ] {
            let row = nodes
                .lines()
                .find(|s| s.split(',').next() == Some(name))
                .unwrap();
            let xyz: Vec<f64> = row
                .split(',')
                .skip(4)
                .take(6)
                .map(|s| s.parse().unwrap())
                .collect();
            let length = (0..3)
                .map(|i| (xyz[i + 3] - xyz[i]).powi(2))
                .sum::<f64>()
                .sqrt();
            assert!((length - span).abs() < 0.00005);
        }
    }

    #[test]
    fn target_retains_asymmetry_and_does_not_compound() {
        let source = preview(REFERENCE_MM).unwrap();
        let p = preview(ENGLAND_2024_MM).unwrap();
        assert!((p.scale * REFERENCE_MM - 1758.0).abs() < 1e-9);
        assert!(p.left_thigh_mm < p.right_thigh_mm && p.left_shank_mm > p.right_shank_mm);
        assert_eq!(preview(REFERENCE_MM).unwrap(), source);
    }

    #[test]
    fn invalid_scale_is_rejected() {
        for mm in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::MIN_POSITIVE] {
            assert!(preview(mm).is_err());
        }
    }
}
