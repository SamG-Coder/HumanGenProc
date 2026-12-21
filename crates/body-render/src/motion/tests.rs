use super::*;

// Decode the GPU-facing representation so checks include row order and units.
fn read(pose: &Palette, i: usize) -> Bone {
    let q = Quat::from_array(pose[2 * i]);
    let d = Quat::from_array(pose[2 * i + 1]);
    assert!(q.is_finite() && d.is_finite() && q.w >= 0.);
    assert!((q.length_squared() - 1.).abs() < 1e-6 && q.dot(d).abs() < 1e-6);
    let t = d * q.conjugate();
    Bone {
        rotation: q,
        translation: Vec3::new(t.x, t.y, t.z) * 2.,
    }
}

#[test]
fn centres_match_archived_rig_in_canonical_metres() {
    let check = |label: &str, expected: Vec3, column: usize| {
        let row = human_assembly::EXPORT_AXES
            .lines()
            .find(|line| line.split(',').next() == Some(label))
            .unwrap();
        let mut xyz = row
            .split(',')
            .skip(column)
            .map(|v| v.parse::<f32>().unwrap());
        let (x, y, z) = (
            xyz.next().unwrap(),
            xyz.next().unwrap(),
            xyz.next().unwrap(),
        );
        assert!(expected.distance(mm(x, z, -y)) < 0.000_002, "{label}");
    };
    check("M | Pelvis", PELVIS, 3);
    check("M | L3 over L4", LUMBAR, 3);
    check("M | C7 over T1", NECK, 3);
    check("M | Cranium over C1", SKULL, 3);
    for (side, letter, name) in [(&LEFT, "L", "left"), (&RIGHT, "R", "right")] {
        check(&format!("Ulna - {name}"), side.ulnar_head, 6);
        for (name, point) in [
            ("Hip", side.hip),
            ("Knee", side.knee),
            ("Talocrural", side.ankle),
            ("SC seat", side.clavicle),
            ("HT 5", side.shoulder),
            ("Elbow", side.elbow),
            ("Scaphoid", side.wrist),
            ("Radioulnar", side.radial_head),
        ] {
            check(&format!("M | {name}.{letter}"), point, 3);
        }
    }
}

#[test]
fn no_gaps_at_joint_centres_across_all_clips() {
    for clip in [walk, idle, look] {
        for frame in 0..720 {
            let rows = clip(frame as f32 / 720.);
            let bones: Skeleton = std::array::from_fn(|i| read(&rows, i));
            let joint = |a: usize, b: usize, rest: Vec3| {
                let gap = bones[a].apply(rest).distance(bones[b].apply(rest));
                assert!(
                    gap < 0.000_01,
                    "bones {a} / {b} at {frame} separated by {gap} m"
                );
            };
            joint(1, 2, NECK);
            joint(2, 3, SKULL);
            for side in [&LEFT, &RIGHT] {
                let i = side.base;
                joint(0, i, side.hip);
                joint(i, i + 1, side.knee);
                joint(i + 1, i + 2, side.ankle);
                joint(i + 2, i + 3, Vec3::new(side.ankle.x, 0.013, 0.132));
                joint(1, i + 4, side.clavicle);
                joint(i + 4, i + 5, side.shoulder);
                joint(i + 5, i + 6, side.elbow);
                joint(i + 6, i + 7, side.wrist);
            }
        }
    }
}

#[test]
fn loops_keep_pose_and_velocity_at_the_seam() {
    for clip in [walk, idle, look] {
        assert_eq!(clip(0.), clip(1.));
        assert_eq!(clip(-0.125), clip(0.875));
        assert_eq!(clip(f32::NAN), clip(0.));
        assert_eq!(clip(f32::INFINITY), clip(0.));
        let dt = 1. / 2048.;
        let prev = clip(1. - dt);
        let mid = clip(0.);
        let next = clip(dt);
        for (i, p) in [
            (0, PELVIS),
            (1, NECK),
            (3, SKULL + Vec3::Z * 0.1),
            (4, LEFT.knee),
            (6, LEFT.ankle),
            (7, mm(79., 0., 190.)),
            (11, LEFT.wrist),
            (12, RIGHT.knee),
            (14, RIGHT.ankle),
            (19, RIGHT.wrist),
        ] {
            let at = |pose| read(pose, i).apply(p);
            let jump = (at(&next) - 2. * at(&mid) + at(&prev)).length() / dt;
            assert!(jump < 0.08, "bone {i} velocity changed by {jump} m/cycle");
        }
    }
}

#[test]
fn heel_and_toe_stay_planted_in_travelling_coordinates() {
    // Horizontal slip on the two fixed pivots, including the rollover.
    // Surface clearance is checked separately against the private mesh.
    for (side, offset) in [(&LEFT, 0.), (&RIGHT, 0.5)] {
        for (i, point, start, end) in [
            (side.base + 2, mm(79. * side.sign, -10., -39.), 0, 37),
            (side.base + 3, mm(79. * side.sign, -4.5, 181.), 25, 62),
        ] {
            let travelled = |frame: i32| {
                let p = frame as f32 / 100.;
                let at = read(&walk(p + offset), i).apply(point);
                Vec3::new(at.x, 0., at.z + 1.260 * p)
            };
            for frame in start..=end {
                assert!(travelled(frame).distance(travelled(start)) < 0.000_01);
            }
        }
    }
}

#[test]
fn walk_alternates_support_and_swings_the_opposite_arm() {
    let strike = walk(0.);
    let other = walk(0.5);
    let stride = read(&strike, 6).apply(LEFT.ankle).z - read(&strike, 14).apply(RIGHT.ankle).z;
    assert!((0.57..0.63).contains(&stride));
    assert!(read(&other, 14).apply(RIGHT.ankle).z - read(&other, 6).apply(LEFT.ankle).z > 0.57);
    for (side, offset) in [(&LEFT, 0.), (&RIGHT, 0.5)] {
        let i = side.base;
        let joint = |row: usize, p, phase: f32| read(&walk(phase + offset), row).apply(p);
        let bend = |phase| {
            let hip = joint(i, side.hip, phase);
            let knee = joint(i, side.knee, phase);
            let ankle = joint(i + 1, side.ankle, phase);
            (knee - hip).angle_between(ankle - knee).to_degrees()
        };
        assert!((16.0..26.).contains(&bend(0.11)));
        assert!(bend(0.42) < 8.);
        assert!((63.0..75.).contains(&bend(0.73)));
        assert!(joint(i + 2, side.ankle, 0.71).y > 0.225);
        assert!(joint(i + 7, side.wrist, 0.45).z - joint(i + 7, side.wrist, 0.).z > 0.18);
        let pelvis = joint(0, PELVIS, 0.30);
        assert!(pelvis.x * side.sign > 0.02);
        assert!((0.032..0.048).contains(&(pelvis.y - joint(0, PELVIS, 0.).y)));
    }
}

#[test]
fn standing_gestures_keep_feet_still_and_allow_independent_head_motion() {
    for clip in [idle, look] {
        for i in 0..100 {
            let pose = clip(i as f32 / 100.);
            for foot in [6, 7, 14, 15] {
                let b = read(&pose, foot);
                assert_eq!(b.rotation, Quat::IDENTITY);
                assert_eq!(b.translation, Vec3::ZERO);
            }
        }
    }
    let chest = |t| read(&idle(t), 1).apply(mm(0., 1410., 74.));
    let rise = chest(0.5) - chest(0.);
    assert!(rise.y > 0.003 && rise.z > 0.004);
    let face = |t| read(&look(t), 3).rotation * Vec3::Z;
    assert!(face(0.28).x > 0.5 && face(0.70).x < -0.38);
    assert!(face(0.30).y < -0.08);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires private assembly and all 20 composition captures"]
fn planted_skin_matches_rest_floor_across_compositions() {
    // CPU evaluation of motion.wgsl's lower_limb on the outer foot surface.
    // No frame captures, graphics adapter or source trial are needed.
    use glam::Vec4;
    use human_assembly::states::Presets;
    use std::{fs, path::Path};
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let body = human_assembly::load_reader(
        &fs::read_to_string(dir.join("assembly/manifest.json")).unwrap(),
        fs::File::open(dir.join("assembly/data.bin")).unwrap(),
    )
    .unwrap();
    let mut presets = Presets::capture(&body).unwrap();
    drop(body);
    let samples: Vec<_> = (0..200)
        .map(|i| walk(i as f32 / 200.).map(Vec4::from_array))
        .collect();

    for percent in 12..=32 {
        let (key, bytes) = if percent == 12 {
            (String::new(), Vec::new())
        } else {
            let key = format!("fat/{percent}");
            let bytes = fs::read(dir.join(format!("{key}.bin"))).unwrap();
            (key, bytes)
        };
        let (body, _) = presets.stage(&key, &bytes, &[]).unwrap();
        let skin = body
            .meshes
            .iter()
            .find(|m| m.layer.starts_with("T09"))
            .unwrap();
        let foot: Vec<_> = skin
            .vertices
            .iter()
            .copied()
            .map(Vec3::from_array)
            .filter(|p| p.y < 0.14)
            .map(|p| {
                let row = if p.x >= 0. { 8 } else { 24 };
                let toes = smooth(0.114, 0.151, p.z);
                let shin = smooth(0.026, 0.107, p.y - 0.48 * p.z.max(0.));
                (p, row, toes, shin)
            })
            .collect();
        let floor = foot.iter().map(|(p, ..)| p.y).fold(f32::INFINITY, f32::min);
        for (frame, pose) in samples.iter().enumerate() {
            let lowest = foot
                .iter()
                .map(|&(p, row, toes, shin)| {
                    let mixed =
                        |i: usize| pose[i + 4].lerp(pose[i + 6], toes).lerp(pose[i + 2], shin);
                    let q = mixed(row);
                    let d = mixed(row + 1);
                    let v = q.truncate();
                    let w = d.truncate();
                    let delta = v.cross(v.cross(p) + q.w * p + w) + q.w * w - d.w * v;
                    p.y + 2. * delta.y / q.length_squared()
                })
                .fold(f32::INFINITY, f32::min);
            let error_mm = (lowest - floor) * 1000.;
            assert!(
                error_mm.abs() < 1.,
                "Sole offset {error_mm} mm at {percent}% frame {frame}"
            );
        }
    }
}
