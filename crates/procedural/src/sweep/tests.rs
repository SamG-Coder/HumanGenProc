use super::*;

fn line() -> [Control; 2] {
    [
        Control::automatic([0., 0., 0.], 1.),
        Control::automatic([0., 0., 0.12], 2.),
    ]
}

fn object<'a>(paths: &'a [&'a [Control]], profile: Profile) -> Sweep<'a> {
    Sweep {
        paths,
        profile,
        radius_metres: 0.003,
        transform: IDENTITY,
    }
}

fn grid() -> Grid {
    Grid {
        origin_mm: [-20.; 3],
        cells: [40; 3],
        step_mm: 5.,
    }
}

#[test]
fn ordered_rings_and_canonical_axes() {
    let controls = line();
    let paths = [controls.as_slice()];
    let mut recipe = object(&paths, Profile::Open);
    recipe.transform[1][3] = 0.01;
    let source = generate_source(&recipe, None).unwrap();
    assert_eq!(source.positions_mm.len(), 13 * 12);
    assert_eq!(source.triangles.len(), 12 * 24);
    assert_eq!(&source.triangles[..2], &[[0, 12, 23], [0, 23, 11]]);
    for (i, points) in source.positions_mm.chunks_exact(12).enumerate() {
        for &[x, y, _] in points {
            assert!((x.hypot(y - 10.) - (3. + i as f32 * 0.25)).abs() < 1e-4);
        }
    }
    let surface = generate(&recipe, None).unwrap();
    assert_eq!(surface.triangles, source.triangles);
    for (q, [x, y, z]) in surface.vertices.iter().zip(source.positions_mm) {
        assert_eq!(*q, [x, z, -y].map(|v| (f64::from(v) / 1000.) as f32));
    }
}

#[test]
fn multiple_paths_keep_caps_and_body_separate() {
    let a = line();
    let mut b = a;
    b[0].position[0] = 0.5;
    b[1].position[0] = 0.5;
    let mesh = generate_source(&object(&[&a, &b], Profile::Capped), None).unwrap();
    assert_eq!(mesh.positions_mm.len(), 2 * (156 + 24));
    assert_eq!(mesh.triangles.len(), 2 * (288 + 20));
    let xyz = &mesh.positions_mm;
    assert_eq!(&xyz[..12], &xyz[348..360]);
    assert_eq!(&xyz[12..24], &xyz[204..216]);
    assert_eq!(&xyz[24..36], &xyz[192..204]);
    assert_eq!(&xyz[36..48], &xyz[48..60]);
    for (i, face) in mesh.triangles[..40].iter().enumerate() {
        assert!(face.iter().all(|&v| v as usize / 12 == i / 10));
    }
    assert!(
        mesh.triangles[40..328]
            .iter()
            .flatten()
            .all(|i| (48..204).contains(i))
    );
    assert!(
        mesh.triangles[328..]
            .iter()
            .flatten()
            .all(|i| (204..360).contains(i))
    );
}

#[test]
fn limit_sampling_includes_single_and_repeated_paths() {
    let mut p = line();
    p[0].outgoing = Some([0.03, 0., 0.03]);
    p[1].incoming = Some([0.03, 0., 0.09]);
    let mesh = generate_source(&object(&[&p, &p], Profile::Subdivided), None).unwrap();
    assert_eq!(mesh.positions_mm.len(), 1200);
    assert_eq!(mesh.triangles.len(), 2304);
    assert_eq!(&mesh.positions_mm[..600], &mesh.positions_mm[600..]);
    assert_eq!(&mesh.triangles[..2], &[[0, 157, 456], [0, 456, 156]]);
    for (first, second) in mesh.triangles[..1152].iter().zip(&mesh.triangles[1152..]) {
        assert!(first.iter().all(|&i| i < 600));
        assert_eq!(first.map(|i| i + 600), *second);
    }
    assert!(mesh.positions_mm.iter().any(|v| v[0] > 20.));
}

#[test]
fn registration_translates_and_clamps_offsets() {
    let controls = line();
    let paths = [controls.as_slice()];
    let recipe = object(&paths, Profile::Open);
    let landmarks = [
        Landmark {
            source_mm: [0.; 3],
            target_mm: [3., 5., 7.],
        },
        Landmark {
            source_mm: [0., 0., 100.],
            target_mm: [3., 5., 107.],
        },
    ];
    let mut map = Registration::new(&landmarks, grid(), 6.).unwrap();
    let source = generate_source(&recipe, None).unwrap();
    let moved = generate_source(&recipe, Some(&mut map)).unwrap();
    let repeated = generate_source(&recipe, Some(&mut map)).unwrap();
    assert_eq!(moved.positions_mm, repeated.positions_mm);
    assert_eq!(source.triangles, moved.triangles);
    for (p, q) in source.positions_mm.iter().zip(&moved.positions_mm) {
        let delta = sub(*q, *p);
        assert!(sub(delta, [3., 5., 7.]).into_iter().all(|x| x.abs() < 1e-5));
    }
    let mut tiny = grid();
    tiny.cells = [2; 3];
    let mut landmarks = landmarks;
    landmarks[1].target_mm[0] = 23.;
    let mut map = Registration::new(&landmarks, tiny, 0.).unwrap();
    let a = map.warp([0., 0., 10.]).unwrap();
    let b = map.warp([0., 0., 90.]).unwrap();
    assert_eq!(a[0], b[0]);
    assert_eq!(a[1], b[1]);
    assert!((b[2] - a[2] - 80.).abs() < 1e-5);
}

#[test]
fn invalid_geometry_is_rejected_before_evaluation() {
    let a = line();
    for p in [&[][..], &a[..1], &[a[0]; 2], &[a[0]; MAX_CONTROLS + 1]] {
        assert!(generate(&object(&[p], Profile::Open), None).is_err());
    }
    let many = vec![a.as_slice(); MAX_PATHS + 1];
    assert!(generate(&object(&many, Profile::Open), None).is_err());
    let mut bad = a;
    bad[1].incoming = Some([f32::INFINITY, 0., 1.]);
    assert!(generate(&object(&[&bad], Profile::Open), None).is_err());
    bad = a;
    bad[1].radius = 0.;
    assert!(generate(&object(&[&bad], Profile::Open), None).is_err());
    let bindings = [a.as_slice()];
    let mut recipe = object(&bindings, Profile::Capped);
    recipe.transform[0] = recipe.transform[1];
    assert!(generate(&recipe, None).is_err());
    recipe.transform = IDENTITY;
    recipe.radius_metres = f32::NAN;
    assert!(generate(&recipe, None).is_err());
}

#[test]
fn invalid_registration_is_rejected() {
    let pt = Landmark {
        source_mm: [0.; 3],
        target_mm: [1.; 3],
    };
    assert!(Registration::new(&[], grid(), 0.).is_err());
    assert!(Registration::new(&[pt; 257], grid(), 6.).is_err());
    assert!(Registration::new(&[pt, pt], grid(), 0.).is_err());
    assert!(Registration::new(&[pt], grid(), -1.).is_err());
    assert!(
        Registration::new(
            &[pt],
            Grid {
                step_mm: 0.,
                ..grid()
            },
            1.
        )
        .is_err()
    );
    assert!(
        Registration::new(
            &[Landmark {
                source_mm: [f32::NAN; 3],
                ..pt
            }],
            grid(),
            1.
        )
        .is_err()
    );
}
