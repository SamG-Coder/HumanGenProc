use super::*;

fn mesh(name: &str, vertices: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>) -> Mesh {
    Mesh {
        name: name.into(),
        layer: String::new(),
        original_vertices: vertices.len(),
        original_triangles: triangles.len(),
        original_slots: 0,
        vertices,
        triangles,
        polygon_indices: Vec::new(),
        material_slots: Vec::new(),
        materials: Vec::new(),
        normals: Vec::new(),
    }
}

// Synthetic lid and flat ocular surfaces, in metres. The muscle is 1 mm
// behind the lid and the globe is 3 mm behind it.
fn fixture(left: bool) -> (Mesh, Vec<Mesh>) {
    let sign = if left { 1. } else { -1. };
    let mut points: Vec<_> = (0..EDGES)
        .map(|i| {
            let angle = (i + 7) as f32 * std::f32::consts::TAU / EDGES as f32;
            [
                sign * (0.030 - 0.014 * angle.cos()),
                1.6 + 0.004 * angle.sin(),
                0.100,
            ]
        })
        .collect();
    let faces = (0..EDGES as u32)
        .rev()
        .map(|i| [i, (i + 1) % EDGES as u32, EDGES as u32])
        .collect();
    points.push([sign * 0.030, 1.6, 0.100]);
    for i in 0..EDGES {
        let [x, y, _] = points[i];
        points.push([x, y, 0.102]);
    }
    let plane = |name: &str, z| {
        let side = if left { 'l' } else { 'r' };
        mesh(
            &format!("{name}.{side}"),
            vec![[-0.2, 1.5, z], [0.2, 1.5, z], [0., 1.7, z]],
            vec![[0, 1, 2]],
        )
    };
    (
        mesh("Skin", points, faces),
        vec![
            plane("Sclera", 0.097),
            plane("Cornea", 0.096),
            plane("Medial rectus muscle", 0.099),
            plane("Lateral rectus muscle", 0.095),
            plane("Superior rectus muscle", 0.095),
            plane("Inferior rectus muscle", 0.095),
        ],
    )
}

#[test]
fn recovered_loop_starts_medially_and_wraps_with_opposite_windings() {
    for left in [true, false] {
        let (skin, eye) = fixture(left);
        let generated = generate(&skin, left, &eye).unwrap();
        assert_eq!(generated.vertices.len(), 3276);
        assert_eq!(generated.triangles.len(), 6048);
        for i in 0..EDGES {
            assert_eq!(
                generated.vertices[i * SAMPLES],
                skin.vertices[(i + EDGES - 7) % EDGES]
            );
        }
        assert_eq!(
            generated.triangles[2 * (RING - 1)],
            if left { [503, 252, 0] } else { [251, 0, 252] }
        );
        assert!(
            generated.vertices[DEPTH * RING..]
                .iter()
                .all(|p| (p[2] - 0.099).abs() < 1e-7)
        );
        // The inferred corner bulges anteriorly only between the two attachments.
        let middle = &generated.vertices[6 * RING..7 * RING];
        assert!(middle.iter().any(|p| p[2] > 0.09975));
        assert!((middle[RING / 2][2] - 0.0995).abs() < 1e-7);
    }
}

#[test]
fn contact_moves_with_the_cover_and_missing_inputs_fail() {
    let (mut skin, mut eye) = fixture(true);
    for p in &mut eye[2].vertices {
        p[2] = 0.094;
    }
    let generated = generate(&skin, true, &eye).unwrap();
    assert!(
        generated.vertices[DEPTH * RING..]
            .iter()
            .all(|p| (p[2] - 0.097).abs() < 1e-7)
    );
    assert!(generate(&skin, true, &eye[1..]).is_err());
    eye[0].triangles[0][2] = u32::MAX;
    assert!(generate(&skin, true, &eye).is_err());
    eye[0].triangles[0][2] = 0;
    assert!(generate(&skin, true, &eye).is_err());
    skin.triangles.pop();
    assert!(lid(&skin, 1.).is_err());
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
#[ignore = "requires the pinned local assembly"]
fn pinned_lining() {
    let body = crate::reference();
    let find = |name: &str| body.meshes.iter().find(|mesh| mesh.name == name).unwrap();
    let skin = find("Skin   |   Outer surface");
    for side in ['l', 'r'] {
        let expected = find(&format!("Marginal conjunctiva estimate.{side}"));
        let eye = [
            "Sclera",
            "Cornea",
            "Medial rectus muscle",
            "Lateral rectus muscle",
            "Superior rectus muscle",
            "Inferior rectus muscle",
        ]
        .map(|name| find(&format!("{name}.{side}")).clone());
        let start = std::time::Instant::now();
        let actual = generate(skin, side == 'l', &eye).unwrap();
        eprintln!("{} {:?}", expected.name, start.elapsed());
        assert_eq!(actual.triangles, expected.triangles);
        assert_eq!(actual.vertices.len(), expected.vertices.len());
        let mut err: Vec<_> = actual
            .vertices
            .iter()
            .zip(&expected.vertices)
            .map(|(&a, &b)| Vec3::from_array(a).distance(Vec3::from_array(b)) * 1000.)
            .collect();
        let rms = (err.iter().map(|e| e * e).sum::<f32>() / err.len() as f32).sqrt();
        let seam = err[..RING].iter().copied().fold(0_f32, f32::max);
        err.sort_unstable_by(f32::total_cmp);
        let peak = *err.last().unwrap();
        eprintln!(
            "RMS {rms:.7} mm, p95 {:.7} mm, peak {peak:.7} mm, seam {seam:.7} mm",
            err[err.len() * 95 / 100]
        );
        // Allow a few single-precision steps at the subject's eye height.
        assert!(rms < 0.0001 && peak < 0.0005 && seam < 0.00001);
    }
}
