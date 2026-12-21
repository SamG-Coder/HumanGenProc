use super::*;

fn fixture() -> Mesh {
    Mesh {
        name: "triangle".into(),
        layer: "T09".into(),
        vertices: vec![[0.; 3], [0.001, 0., 0.], [0., 0.02, 0.]],
        triangles: vec![[0, 1, 2]],
        polygon_indices: vec![0],
        original_vertices: 3,
        original_triangles: 1,
        original_slots: 0,
        normals: vec![],
        material_slots: vec![],
        materials: vec![],
    }
}

#[test]
fn shell_winding_and_local_depth_clamp() {
    let skin = fixture();
    for percent in [12, 32] {
        let shell = generate(&skin, percent).unwrap();
        assert_eq!(shell.vertices.len(), 6);
        assert_eq!(shell.triangles.len(), 8);
        assert!(boundary(6, &shell.triangles).is_empty());
        assert_eq!(shell.triangles[..2], [[0, 1, 2], [3, 5, 4]]);
        let thickness = (3. + 0.36 * f32::from(percent - 12)) / 1000.;
        for (i, depth) in [0.001, 0.001, thickness].into_iter().enumerate() {
            assert!((shell.vertices[i][2] + 0.0014).abs() < 1e-8);
            assert!((shell.vertices[i + 3][2] + 0.0014 + depth).abs() < 1e-8);
        }
    }
}

#[test]
fn cut_edge_still_limits_a_vertex_without_faces() {
    let points = [Vec3::X, Vec3::X * 1.5];
    let inner = offset::<true>(&points, &[], &[], 3.0, &[[0, 1]]);
    assert_eq!(inner, [Vec3::X * 0.5, Vec3::X]);
}

#[test]
fn quad_diagonal_does_not_limit_thickness() {
    // The short diagonal between 0 and 2 is not an edge of the polygon.
    let mut skin = fixture();
    skin.vertices = vec![
        [0., 0., 0.],
        [0.0005, -0.02, 0.],
        [0.001, 0., 0.],
        [0.0005, 0.02, 0.],
    ];
    skin.triangles.push([0, 2, 3]);
    skin.polygon_indices.push(0);
    let shell = generate(&skin, 12).unwrap();
    assert!(boundary(8, &shell.triangles).is_empty());
    for point in &shell.vertices[4..] {
        assert!((point[2] + 0.0044).abs() < 1e-8);
    }
}

#[test]
fn rejects_invalid_inputs() {
    let mut skin = fixture();
    assert!(generate(&skin, 11).is_err());
    assert!(generate(&skin, 33).is_err());
    skin.triangles[0][2] = 3;
    assert!(generate(&skin, 12).is_err());
    skin.triangles[0][2] = 1;
    assert!(generate(&skin, 12).is_err());
    skin.triangles[0][2] = 2;
    skin.vertices[0][0] = f32::NAN;
    assert!(generate(&skin, 12).is_err());
}

#[cfg(not(target_arch = "wasm32"))]
fn mapped_faces(triangles: &[Face], skin_ids: &[usize]) -> Vec<Face> {
    let mut out: Vec<_> = triangles
        .iter()
        .map(|tri| {
            tri.map(|i| {
                let i = i as usize;
                (2 * skin_ids[i % skin_ids.len()] + i / skin_ids.len()) as u32
            })
        })
        .collect();
    out.sort_unstable();
    out
}

// Compare by originating skin point: the estimated support can omit or
// retain different points, shifting almost every subsequent array index.
#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private assembly and all body composition captures"]
fn all_compositions_from_skin() {
    use human_assembly::states::Presets;
    use std::{path::Path, time::Instant};
    let body = crate::reference();
    let fat = &body.meshes[57];
    let skin = &body.meshes[1652];
    let mut reference_ids = Vec::new();
    let mut candidates = skin.vertices.iter().enumerate();
    let n = fat.vertices.len() / 2;
    for &v in &fat.vertices[..n] {
        let (i, _) = candidates
            .find(|&(_, &p)| (Vec3::from(p).distance(v.into()) - 0.0014).abs() <= 5e-7)
            .unwrap();
        reference_ids.push(i);
    }
    let expected = mapped_faces(&fat.triangles, &reference_ids);
    let mut source = vec![None; skin.vertices.len()];
    for (i, &id) in reference_ids.iter().enumerate() {
        source[id] = Some(i);
    }
    let mut presets = Presets::capture(&body).unwrap();
    drop(body);
    let mut times = vec![];
    for percent in 12..=32 {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let key = if percent == 12 {
            String::new()
        } else {
            format!("fat/{percent}")
        };
        let data = if percent == 12 {
            Vec::new()
        } else {
            std::fs::read(dir.join(format!("{key}.bin"))).unwrap()
        };
        let (body, _) = presets.stage(&key, &data, &[]).unwrap();
        let skin = &body.meshes[1652];
        let fat = &body.meshes[57];
        let now = Instant::now();
        let surface = generate(skin, percent).unwrap();
        times.push(now.elapsed().as_secs_f64() * 1000.);
        let ids: Vec<_> = supports(skin, &boundary(skin.vertices.len(), &skin.triangles))
            .iter()
            .enumerate()
            .filter_map(|(i, &excluded)| (!excluded).then_some(i))
            .collect();
        assert_eq!(surface.vertices.len(), 2 * ids.len());
        assert!(boundary(surface.vertices.len(), &surface.triangles).is_empty());
        let faces = mapped_faces(&surface.triangles, &ids);
        let mut remaining = &expected[..];
        let mut matches = 0;
        for face in &faces {
            while !remaining.is_empty() && remaining[0] < *face {
                remaining = &remaining[1..];
            }
            if remaining.first() == Some(face) {
                matches += 1;
                remaining = &remaining[1..];
            }
        }
        let mut errors = Vec::new();
        for (i, &id) in ids.iter().enumerate() {
            if let Some(j) = source[id] {
                for k in 0..2 {
                    let a = Vec3::from(surface.vertices[i + k * ids.len()]);
                    let b = Vec3::from(fat.vertices[j + k * n]);
                    errors.push(a.distance(b) * 1000.);
                }
            }
        }
        let matched = errors.len();
        let rms =
            (errors.iter().map(|&e| f64::from(e).powi(2)).sum::<f64>() / matched as f64).sqrt();
        errors.sort_unstable_by(f32::total_cmp);
        // Regression bounds include the estimated aperture. These checks
        // cover both extra and missing samples, not only the intersection.
        assert!(matched * 1000 >= 999 * surface.vertices.len().max(fat.vertices.len()));
        assert!(matches * 1000 >= 999 * faces.len().max(expected.len()));
        assert!(rms < 0.004 && errors[matched * 99 / 100] < 0.001 && errors[matched - 1] < 0.6);
        println!(
            "fat {percent} generated {} vertices {} faces, matched {matched} vertices {matches} faces, rms {rms:.6} mm p99 {:.6} mm max {:.6} mm, {} over 0.1 mm",
            surface.vertices.len(),
            faces.len(),
            errors[matched * 99 / 100],
            errors[matched - 1],
            errors.iter().filter(|&&e| e > 0.1).count()
        );
    }
    times.sort_unstable_by(f64::total_cmp);
    println!("Median generation {:.3} ms", times[times.len() / 2]);
}
