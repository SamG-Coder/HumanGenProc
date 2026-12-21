use super::*;

#[test]
fn reject_missing_invalid_and_nonfinite_skin() {
    assert!(normals(&[], &[]).is_err());
    assert!(normals(&[DVec3::ZERO; 3], &[[0, 1, 3]]).is_err());
    assert!(normals(&[DVec3::NAN; 3], &[[0, 1, 2]]).is_err());
    let empty = Skin {
        vertices: Vec::new(),
        normals: Vec::new(),
        faces: Vec::new(),
    };
    assert!(scatter(&empty, &REGIONS[0]).is_err());
}

#[test]
fn regional_controls_and_dormant_beard_are_distinct() {
    assert_eq!(REGIONS.len(), 16);
    assert_eq!(REGIONS.iter().map(|r| r.pool).sum::<usize>(), 280_192);
    assert_eq!(
        REGIONS
            .iter()
            .filter(|r| r.beard())
            .map(|r| r.pool)
            .sum::<usize>(),
        5983
    );
    assert_eq!(melanin("Upper lip"), Some(0.64));
    assert_eq!(melanin("Fine facial hair"), Some(0.28));
    assert_eq!(melanin("Chest"), Some(0.60));
    assert_eq!(melanin(""), None);
    assert_eq!(maturity(DVec3::ZERO, 0.25), 25.);
}

#[test]
fn single_triangle_grows_deterministic_tapered_strands_on_the_skin() {
    let vertices = vec![
        DVec3::new(30., -90., 1570.),
        DVec3::new(55., -90., 1570.),
        DVec3::new(40., -90., 1585.),
    ];
    let ids = [0, 1, 2];
    let normals = normals(&vertices, &[ids]).unwrap();
    assert!(normals.iter().all(|n| (*n + DVec3::Y).length() < 1e-6));
    let face = surface::Face {
        ids,
        centre: (vertices[0] + vertices[1] + vertices[2]) / 3.,
        normal: DVec3::NEG_Y,
        area: 187.5,
        arm: false,
        leg: false,
    };
    let skin = Skin {
        vertices,
        normals,
        faces: vec![face],
    };
    let fine = REGIONS
        .iter()
        .find(|r| r.name == "Fine facial hair")
        .unwrap();
    let a = bank(&skin, fine).unwrap();
    let b = bank(&skin, fine).unwrap();
    assert_eq!(a.anchors.len(), 930);
    assert_eq!(a.positions, b.positions);
    assert_eq!(a.weights, b.weights);
    assert_eq!(a.radii, b.radii);
    for i in 0..a.anchors.len() {
        assert_eq!(a.anchors[i], ids);
        let [u, v, w] = a.weights[i];
        assert!((u + v + w - 1.).abs() < 1e-6);
        let root = a.positions[POINTS * i];
        assert!((root[0] - (30. * u + 55. * v + 40. * w) / 1000.).abs() < 1e-6);
        assert!((root[1] - (1570. * u + 1570. * v + 1585. * w) / 1000.).abs() < 1e-6);
        assert!((root[2] - 0.09).abs() < 1e-6);
        let radii = &a.radii[i * POINTS..(i + 1) * POINTS];
        assert!(radii.windows(2).all(|r| r[0] > r[1]));
        assert!((radii[6] / radii[0] - 0.035).abs() < 1e-6);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires private rest assembly and optional beard banks"]
fn generated_guides_match_rest_skin_and_enabled_beard() {
    use std::time::Instant;
    let mut body = crate::reference();
    let skin = body
        .meshes
        .iter()
        .position(|m| m.name == "Skin   |   Outer surface")
        .unwrap();
    let now = Instant::now();
    let guides = generate(&body.meshes[skin]).unwrap();
    println!("Generated 16 body regions in {:?}", now.elapsed());
    let compare = |region: &Hair, source: &Hair| {
        assert_eq!(region.points, source.points);
        assert!(region.anchors == source.anchors, "{} anchors", region.name);
        assert!(
            region.weights == source.weights,
            "{} barycentric weights",
            region.name
        );
        assert!(region.radii == source.radii, "{} radii", region.name);
        assert_eq!(region.positions.len(), source.positions.len());
        let max = region
            .positions
            .iter()
            .zip(&source.positions)
            .map(|(&a, &b)| Vec3::from(a).distance(Vec3::from(b)))
            .fold(0f32, f32::max);
        println!(
            "{} guides {}, max displacement {} um",
            region.name,
            region.anchors.len(),
            max * 1e6
        );
        assert!(
            max <= 1e-6,
            "{} changed by more than one micrometre",
            region.name
        );
    };
    assert_eq!(guides.len(), 16);
    assert_eq!(
        guides.iter().map(|g| g.anchors.len()).sum::<usize>(),
        203_142
    );
    for region in &guides {
        compare(
            region,
            body.hair.iter().find(|h| h.name == region.name).unwrap(),
        );
    }
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/beard/guides.bin");
    human_assembly::beard::activate(&mut body, &std::fs::read(path).unwrap()).unwrap();
    let extra = beard(&body.meshes[skin]).unwrap();
    assert_eq!(extra.len(), 3);
    for region in &extra {
        compare(
            region,
            body.hair.iter().find(|h| h.name == region.name).unwrap(),
        );
    }
}
