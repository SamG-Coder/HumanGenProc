//! Adult stature measurements of the frame 240 REST assembly.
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
    pub delta_m: f32,
    pub left_thigh_mm: f64,
    pub right_thigh_mm: f64,
    pub left_shank_mm: f64,
    pub right_shank_mm: f64,
}

/// Vertical landmark changes from British male 5th–95th percentile
/// spans in Bodyspace table 2.3. Popliteal height proxies the knee axis.
/// This interpolation is a design estimate, not an individual regression.
pub fn offsets(delta: f32) -> [f32; 4] {
    [95., 160., 220., 230.].map(|span| delta * (span / 230.))
}

// Linear shaft, eased ends. Must agree with stature_ramp in body.wgsl.
pub fn map_height(y: f32, delta: f32) -> f32 {
    let mut result = y;
    let mut start = 0.;
    for ((a, b), end) in [
        (0.060, 0.478),
        (0.480, 0.905),
        (0.907, 1.409),
        (1.409, 1.49),
    ]
    .into_iter()
    .zip(offsets(delta))
    {
        let t = ((y - a) / (b - a)).clamp(0., 1.);
        let u = t.min(1. - t);
        let r = if u < 0.1 { 5. * u * u } else { u - 0.05 } / 0.9;
        result += (end - start) * if t < 0.5 { r } else { 1. - r };
        start = end;
    }
    result
}

pub fn preview(target_mm: f64) -> Result<Preview, &'static str> {
    let scale = target_mm / REFERENCE_MM;
    if !scale.is_normal() || scale <= 0.0 {
        return Err("Height must yield a positive finite scale");
    }
    let delta = target_mm - REFERENCE_MM;
    let length = |span: f64, rise: f64, share: f64| {
        let change = delta * share / 230.;
        (span * span + change * (2. * rise + change)).sqrt()
    };
    Ok(Preview {
        scale,
        delta_m: (delta / 1000.) as f32,
        left_thigh_mm: length(425.97545296683757, 425.853978, 65.),
        right_thigh_mm: length(428.5489241532926, 428.470522, 65.),
        left_shank_mm: length(421.6924721101459, 421.636892, 95.),
        right_shank_mm: length(420.3823215818692, 420.352477, 95.),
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
    fn shafts_change_length_but_feet_and_head_keep_their_size() {
        for mm in [1400., 1625., REFERENCE_MM, 1855., 2000.] {
            let p = preview(mm).unwrap();
            let map = |y| map_height(y, p.delta_m);
            assert_eq!(map(0.055), 0.055);
            assert!((map(1.7210442) - SOLE_MM as f32 / 1000. - mm as f32 / 1000.).abs() < 1e-6);
            assert!((map(1.72) - map(1.50) - 0.22).abs() < 1e-6);
            assert!((map(0.479) - 0.479 - p.delta_m * 95. / 230.).abs() < 1e-6);
            for i in 0..1721 {
                let y = i as f32 / 1000.;
                assert!(map(y + 0.001) > map(y));
            }
        }
    }

    #[test]
    fn invalid_scale_is_rejected() {
        for mm in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::MIN_POSITIVE] {
            assert!(preview(mm).is_err());
        }
    }
}
