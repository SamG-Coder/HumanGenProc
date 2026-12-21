use super::*;

fn triangle() -> Mesh {
    Mesh {
        name: "test skin".into(),
        layer: "T09".into(),
        original_vertices: 3,
        original_triangles: 1,
        original_slots: 1,
        materials: vec![None],
        polygon_indices: vec![0],
        material_slots: vec![0],
        normals: Vec::new(),
        vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        triangles: vec![[0, 1, 2]],
    }
}

fn guide(name: &str) -> Hair {
    Hair {
        name: name.into(),
        points: 2,
        anchors: vec![[0, 1, 2]],
        weights: vec![[0.5, 0.25, 0.25]],
        positions: vec![[0.25, 0.25, 0.], [0.25, 0.25, 0.005]],
        radii: vec![0.00003, 0.000001],
    }
}

#[test]
fn rotation_and_scaling_follow_surface_without_changing_length() {
    let mut mesh = triangle();
    let beard = Beard::prepare(&mesh, vec![guide("Cheeks")]).unwrap();
    let mut guides = [guide("Chest"), guide("Cheeks")];
    guides[1].positions.clear();
    mesh.vertices = vec![[1., 0., 1.], [1., 2., 1.], [1., 0., 4.]];
    beard.activate(&mesh, &mut guides).unwrap();
    assert_eq!(guides[0].positions, guide("Chest").positions);
    assert_eq!(guides[1].positions[0], [1., 0.5, 1.75]);
    assert_eq!(guides[1].positions[1], [1.005, 0.5, 1.75]);
    let original = guides[1].positions.clone();
    beard.activate(&mesh, &mut guides).unwrap();
    assert_eq!(guides[1].positions, original);
}

#[test]
fn invalid_poses_and_incomplete_banks_fail_before_mutation() {
    let mut mesh = triangle();
    let beard = Beard::prepare(&mesh, vec![guide("Cheeks"), guide("Upper lip")]).unwrap();
    let mut guides = [guide("Cheeks"), guide("Upper lip")];
    guides[0].positions.clear();
    assert!(beard.activate(&mesh, &mut guides[..1]).is_err());
    mesh.triangles[0].swap(1, 2);
    assert!(beard.activate(&mesh, &mut guides).is_err());
    mesh.triangles[0].swap(1, 2);
    mesh.vertices[2] = mesh.vertices[1];
    assert!(beard.activate(&mesh, &mut guides).is_err());
    mesh.vertices.pop();
    assert!(beard.activate(&mesh, &mut guides).is_err());
    assert!(guides[0].positions.is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
fn check_roots(g: &Hair, skin: &Mesh) -> f64 {
    use glam::DVec3;
    let mut maximum = 0f64;
    for (i, (&ids, &weights)) in g.anchors.iter().zip(&g.weights).enumerate() {
        let [a, b, c] = ids.map(|id| DVec3::from(skin.vertices[id as usize].map(f64::from)));
        let [x, y, z] = weights.map(f64::from);
        let actual = DVec3::from(g.positions[g.points * i].map(f64::from));
        let delta = actual.distance(a * x + b * y + c * z);
        assert!(
            delta <= 1e-6,
            "{} strand {i} detached by {} um",
            g.name,
            delta * 1e6
        );
        maximum = maximum.max(delta);
    }
    maximum
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private frame 240 assembly, beard banks and 20 fat captures"]
fn ordered_groom_and_beard_match_all_21_compositions() {
    use human_assembly::states::Presets;
    use std::{fs, time::Instant};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let reference = crate::reference();
    let index = reference
        .meshes
        .iter()
        .position(|m| m.name == "Skin   |   Outer surface")
        .unwrap();
    let skin = &reference.meshes[index];
    let start = Instant::now();
    let mut generated = rest(skin).unwrap();
    let rest_time = start.elapsed();
    assert_eq!(generated.len(), 22);
    assert_eq!(
        generated.iter().map(|g| g.anchors.len()).sum::<usize>(),
        204_380
    );
    assert_eq!(
        generated.iter().map(|g| g.positions.len()).sum::<usize>(),
        1_433_542
    );
    let mut attachment = 0f64;
    let mut worst = 0f32;
    let mut samples = 0usize;
    let mut sum = 0f64;
    for (g, expected) in generated.iter().zip(&reference.hair) {
        assert_eq!(g.name, expected.name);
        assert_eq!(g.points, expected.points);
        assert_eq!(g.positions.len(), expected.positions.len());
        assert!(g.anchors == expected.anchors, "{} anchors", g.name);
        assert!(g.radii == expected.radii, "{} radii", g.name);
        assert!(
            g.weights
                .iter()
                .flatten()
                .zip(expected.weights.iter().flatten())
                .all(|(a, b)| (a - b).abs() < 5e-6)
        );
        attachment = attachment.max(check_roots(g, skin));
        for (&p, &q) in g.positions.iter().zip(&expected.positions) {
            let d = Vec3::from(p).distance(Vec3::from(q));
            worst = worst.max(d);
            sum += f64::from(d).powi(2);
            samples += 1;
        }
    }
    println!(
        "22 banks {:?}, {} samples RMS {} um max {} um, worst attachment {} um",
        rest_time,
        samples,
        (sum / samples as f64).sqrt() * 1e6,
        worst * 1e6,
        attachment * 1e6
    );
    assert!(worst <= 1e-6);
    let start = Instant::now();
    let beard = Beard::new(skin).unwrap();
    println!("Beard preparation {:?}", start.elapsed());
    let mut templates = Presets::capture(&reference).unwrap();
    drop(reference);
    let bank = fs::read(dir.join("beard/guides.bin")).unwrap();
    let mut times = Vec::new();
    let mut maximum = 0f32;
    let mut total = 0usize;
    let mut squares = 0f64;
    for percent in 12..=32 {
        let (key, bytes) = if percent == 12 {
            (String::new(), Vec::new())
        } else {
            let key = format!("fat/{percent}");
            let bytes = fs::read(dir.join(format!("{key}.bin"))).unwrap();
            (key, bytes)
        };
        let (body, expected) = templates.stage(&key, &bytes, &bank).unwrap();
        let skin = &body.meshes[index];
        let start = Instant::now();
        beard.activate(skin, &mut generated).unwrap();
        times.push(start.elapsed());
        let mut count = 0;
        for (region, source) in generated.iter().zip(expected.iter()) {
            if !matches!(
                region.name.as_str(),
                "Cheeks" | "Jaw and chin" | "Upper lip"
            ) {
                continue;
            }
            count += region.anchors.len();
            assert_eq!(region.name, source.name);
            assert!(
                region.anchors == source.anchors
                    && region.weights == source.weights
                    && region.radii == source.radii
            );
            assert_eq!(region.positions.len(), source.positions.len());
            attachment = attachment.max(check_roots(region, skin));
            for (&p, &q) in region.positions.iter().zip(&source.positions) {
                let d = Vec3::from(p).distance(Vec3::from(q));
                assert!(
                    d <= 1e-6,
                    "{} {}% diff {} um",
                    region.name,
                    percent,
                    d * 1e6
                );
                maximum = maximum.max(d);
                squares += f64::from(d).powi(2);
                total += 1;
            }
        }
        assert_eq!(count, 5983);
        templates.release();
    }
    times.sort_unstable();
    assert_eq!(total, 21 * 5983 * 7);
    println!(
        "Beard on 21 compositions, {} samples, RMS {} um, worst {} um, max root error {} um, median activation {:?}",
        total,
        (squares / total as f64).sqrt() * 1e6,
        maximum * 1e6,
        attachment * 1e6,
        times[10]
    );
}
