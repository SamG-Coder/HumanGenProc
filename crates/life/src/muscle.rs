//! T04 snapshots from the Blender 12% walk. See docs/muscle-step.md for extraction.
//! The motion and alignment residuals share vertices, units and rest pose.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MuscleSample {
    pub frame: u32,
    /// Includes fascia and tendons. Not a count of individual muscles.
    pub meshes: u32,
    pub vertices: u32,
    /// RMS Euclidean distance from rest in Blender world coordinates.
    pub rms_motion_mm: f64,
    pub max_motion_mm: f64,
    /// RMS displacement remaining after each mesh's best rigid fit.
    pub rms_deformation_mm: f64,
    /// Maximum discrepancy of the independent dual-quaternion replay.
    pub max_replay_error_mm: f64,
}

/// Resolve a measured walk frame without interpolating motion or activation.
pub fn sample(frame: u32) -> Result<MuscleSample, &'static str> {
    let (rms_motion_mm, max_motion_mm, rms_deformation_mm, max_replay_error_mm) = match frame {
        1 => (111.172508, 426.186005, 4.556382, 0.000617677),
        18 => (95.784836, 448.681909, 4.724235, 0.000571570),
        35 => (75.797701, 397.274988, 4.761346, 0.000537505),
        _ => return Err("Select Blender walk frame 1, 18 or 35 at 12% body fat"),
    };
    Ok(MuscleSample {
        frame,
        meshes: 615,
        vertices: 1_067_517,
        rms_motion_mm,
        max_motion_mm,
        rms_deformation_mm,
        max_replay_error_mm,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_preserve_pose_and_independent_error_measures() {
        for (frame, deformation, peak) in [
            (1, 4.556382, 426.186005),
            (18, 4.724235, 448.681909),
            (35, 4.761346, 397.274988),
        ] {
            let s = sample(frame).unwrap();
            assert_eq!((s.frame, s.meshes, s.vertices), (frame, 615, 1_067_517));
            assert_eq!(s.rms_deformation_mm, deformation);
            assert_eq!(s.max_motion_mm, peak);
            assert!((deformation..peak).contains(&s.rms_motion_mm));
            assert!((0.0..0.001).contains(&s.max_replay_error_mm));
        }
    }

    #[test]
    fn rejects_unsampled_and_rest_frames() {
        for frame in [0, 2, 17, 19, 34, 36, 240, u32::MAX] {
            assert!(sample(frame).is_err());
        }
    }
}
