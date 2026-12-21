use super::*;

fn patch() -> Mesh {
    Mesh {
        name: "Crown patch".into(),
        layer: "T09   Skin".into(),
        vertices: vec![[0., 1.72, 0.], [0., 1.72, 0.01], [0.01, 1.72, 0.]],
        triangles: vec![[0, 1, 2]],
        normals: vec![],
        polygon_indices: vec![],
        materials: vec![],
        material_slots: vec![],
        original_vertices: 3,
        original_triangles: 1,
        original_slots: 0,
    }
}

fn style(scalp: &Scalp, cut: u8, seed: u32) -> Batch {
    let mut batch = Batch::default();
    build(&mut batch, scalp, cut, seed, 0).unwrap();
    batch
}

fn roots(batch: &Batch) -> Vec<[u32; 3]> {
    batch
        .vertices
        .chunks_exact(2)
        .filter(|p| p[0][5].to_ne_bytes()[2] == 0)
        .map(|p| [p[0][0], p[0][1], p[0][2]])
        .collect()
}

#[test]
fn card_samples_follow_full_cut_guides() {
    let scalp = extract(&patch(), None).unwrap();
    let full = style(&scalp, 10, 511);
    let mut card = Batch::default();
    build_sampled(&mut card, &scalp, 10, 511, 0, true).unwrap();
    assert!(!card.indices.is_empty() && card.indices.len() < full.indices.len());
    let mut original = full.vertices.iter();
    for v in card.vertices {
        let mut expected = v;
        let mut params = v[5].to_ne_bytes();
        assert_eq!(params[1], 253);
        params[1] = 254;
        expected[5] = u32::from_ne_bytes(params);
        assert!(original.any(|p| *p == expected));
    }
}

#[test]
fn adjacent_follicles_share_a_seeded_lock_target() {
    let p = Vec3::new(0., 13. * 132., 0.);
    let q = p + Vec3::new(2., 0., 1.);
    let (a, spin, bend) = lock_guide(p, 511, 13., Vec3::ZERO);
    let (b, other_spin, other_bend) = lock_guide(q, 511, 13., Vec3::ONE);
    assert!((p + a).abs_diff_eq(q + b, 1e-5));
    assert_eq!((spin, bend), (other_spin, other_bend));
    let (_, next_spin, next_bend) = lock_guide(p, 512, 13., Vec3::ZERO);
    assert_ne!((spin, bend), (next_spin, next_bend));
}

#[test]
fn scalp_lock_variation_preserves_geometry_budget() {
    let scalp = extract(&patch(), None).unwrap();
    let mut previous = Batch::default();
    build(&mut previous, &scalp, 10, 511, 4).unwrap();
    let mut changed = Batch::default();
    build(&mut changed, &scalp, 10, 512, 4).unwrap();
    assert_eq!(roots(&previous), roots(&changed));
    assert_ne!(previous.vertices, changed.vertices);
    assert_eq!(previous.size(), changed.size());
    assert_eq!(previous.vertices.len(), 16 * scalp.roots.len());
    assert_eq!(previous.indices.len(), 42 * scalp.roots.len());
}

#[test]
fn crown_profile_preserves_follicles_or_removes_the_crown() {
    let scalp = extract(&patch(), None).unwrap();
    let mut full = Batch::default();
    build(&mut full, &scalp, 2, 511, 1).unwrap();
    assert_eq!(roots(&full), roots(&style(&scalp, 2, 511)));
    let mut bare = Batch::default();
    build(&mut bare, &scalp, 2, 511, 2).unwrap();
    assert!(bare.vertices.is_empty());
}

#[test]
fn deterministic_styles_share_the_skin_surface() {
    let scalp = extract(&patch(), None).unwrap();
    assert_eq!(scalp.roots.len(), 41);
    let buzz = style(&scalp, 1, 511);
    let crop = style(&scalp, 2, 511);
    let swept = style(&scalp, 3, 511);
    let replay = style(&extract(&patch(), None).unwrap(), 3, 511);
    assert_eq!(swept.vertices, replay.vertices);
    assert_eq!(swept.indices, replay.indices);
    assert_ne!(swept.vertices, style(&scalp, 3, 512).vertices);
    assert!(
        buzz.vertices.len() < crop.vertices.len() && crop.vertices.len() < swept.vertices.len()
    );
    let starts = roots(&buzz);
    assert_eq!(starts.len(), 41);
    assert_eq!(starts, roots(&crop));
    assert_eq!(starts, roots(&swept));
    for p in starts {
        let [x, y, z] = p.map(f32::from_bits);
        assert!(x >= 0. && z >= 0. && x + z <= 0.010001 && (y - 1.72).abs() < 1e-6);
    }
}

#[test]
fn every_cut_has_distinct_replayable_geometry_on_the_same_roots() {
    let scalp = extract(&patch(), None).unwrap();
    let starts = roots(&style(&scalp, 1, 511));
    let mut shapes = std::collections::HashSet::new();
    for cut in 1..=11 {
        let batch = style(&scalp, cut, 511);
        assert_eq!(roots(&batch), starts);
        assert_eq!(batch.vertices, style(&scalp, cut, 511).vertices);
        let positions: Vec<_> = batch.vertices.iter().map(|v| [v[0], v[1], v[2]]).collect();
        assert!(shapes.insert(positions));
    }
}

#[test]
fn historical_profiles_change_the_locks_without_moving_roots() {
    let scalp = extract(&patch(), None).unwrap();
    let starts = roots(&style(&scalp, 2, 511));
    let mut shapes = std::collections::HashSet::new();
    for profile in 3..=6 {
        let render = || {
            let mut batch = Batch::default();
            build(&mut batch, &scalp, 2, 511, profile).unwrap();
            batch
        };
        let batch = render();
        assert_eq!(roots(&batch), starts);
        assert_eq!(batch.vertices, render().vertices);
        let positions: Vec<_> = batch.vertices.iter().map(|v| [v[0], v[1], v[2]]).collect();
        assert!(shapes.insert(positions));
    }
    assert!(build(&mut Batch::default(), &scalp, 2, 511, 7).is_err());
}

#[test]
fn changing_one_triangle_keeps_other_follicles_in_place() {
    let mut skin = patch();
    skin.vertices.extend(
        skin.vertices
            .clone()
            .into_iter()
            .map(|[x, y, z]| [x + 0.03, y, z]),
    );
    skin.triangles.push([3, 4, 5]);
    let unaffected = |skin: &Mesh| {
        let scalp = extract(skin, None).unwrap();
        let batch = style(&scalp, 1, 511);
        let mut strands: Vec<_> = batch
            .vertices
            .chunks_exact(6)
            .filter(|v| f32::from_bits(v[0][0]) > 0.02)
            .map(|v| v.to_vec())
            .collect();
        strands.sort_unstable();
        strands
    };
    let original = unaffected(&skin);
    assert_eq!(original.len(), 41);
    skin.vertices[2][0] *= 0.25;
    assert_eq!(original, unaffected(&skin));
}
#[test]
fn every_segment_is_tapered_and_indexed_once() {
    let scalp = extract(&patch(), None).unwrap();
    let batch = style(&scalp, 3, 0);
    let mut seen = vec![false; batch.vertices.len() / 2];
    for face in batch.indices.chunks_exact(6) {
        let k = face[0];
        assert_eq!(face, [k, k + 1, k + 2, k + 2, k + 1, k + 3]);
        assert_eq!(k % 2, 0);
        assert!(!std::mem::replace(&mut seen[k as usize / 2], true));
    }
    let mut previous = (0, 0);
    for (p, indexed) in batch.vertices.chunks_exact(2).zip(seen) {
        assert_eq!(p[0][..3], p[1][..3]);
        assert_eq!(p[0][4..], p[1][4..]);
        assert_eq!(p[0][4].to_ne_bytes()[3], 7);
        let [_, marker, t, fine] = p[0][5].to_ne_bytes();
        assert_eq!(marker, 254);
        let coarse = p[1][3].to_ne_bytes()[3];
        assert_eq!(p[0][3].to_ne_bytes()[3] as i8, -(coarse as i8));
        assert!(coarse > 0 && coarse <= 127);
        assert_eq!(indexed, t != 255);
        assert!(t == 0 || (coarse, fine) < previous);
        previous = (coarse, fine);
    }
}

#[test]
fn reference_and_rejected_cuts_leave_existing_ribbons_untouched() {
    let mut skin = patch();
    let scalp = extract(&skin, None).unwrap();
    let mut batch = style(&scalp, 2, 0);
    let before = (batch.vertices.clone(), batch.indices.clone());
    build(&mut batch, &scalp, 0, 511, 0).unwrap();
    assert!(build(&mut batch, &scalp, 12, 511, 0).is_err());
    assert_eq!(before, (batch.vertices, batch.indices));
    skin.triangles[0][0] = 3;
    assert!(extract(&skin, None).is_err());
    skin.triangles[0][0] = 0;
    skin.vertices[0][0] = f32::NAN;
    assert!(extract(&skin, None).is_err());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires private assembly and composition sample"]
fn registered_and_raw_scalps_keep_all_cuts_clear_of_face_and_ears() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let mut body = human_assembly::load_reader(
        &std::fs::read_to_string(dir.join("assembly/manifest.json")).unwrap(),
        std::fs::File::open(dir.join("assembly/data.bin")).unwrap(),
    )
    .unwrap();
    let mesh = |name| body.meshes.iter().find(|m| m.name == name).unwrap();
    let fit = Fit::new(
        mesh("Cranium"),
        mesh("Epicranial aponeurosis.l"),
        mesh("Epicranial aponeurosis.r"),
    )
    .unwrap();
    let check = |skin: &Mesh, registration| {
        let scalp = extract(skin, registration).unwrap();
        for (cut, profile) in [(3, 3), (10, 4), (2, 5), (6, 6)] {
            let mut batch = Batch::default();
            build(&mut batch, &scalp, cut, 511, profile).unwrap();
            assert!(
                batch.size() < super::super::LIMIT,
                "profile {profile} {} bytes",
                batch.size()
            );
            eprintln!("profile {profile} {} bytes", batch.size());
            assert_eq!(roots(&batch), roots(&style(&scalp, 1, 511)));
            for strand in batch.vertices.chunks_exact(16) {
                let mut previous = None;
                for p in strand.iter().step_by(2) {
                    let position = Vec3::new(
                        f32::from_bits(p[0]),
                        f32::from_bits(p[1]),
                        f32::from_bits(p[2]),
                    );
                    assert!(position.is_finite());
                    if let Some(last) = previous {
                        assert!(position.distance(last) < 0.05);
                    }
                    previous = Some(position);
                }
            }
        }
        let mut last = 0;
        for cut in 1..=11 {
            let batch = style(&scalp, cut, 511);
            let starts = roots(&batch);
            assert!((25_000..=60_000).contains(&starts.len()));
            assert_eq!(
                starts.len(),
                batch.vertices.len() / 2 - batch.indices.len() / 6
            );
            assert!(batch.size() < super::super::LIMIT, "oversize cut {cut}");
            if cut <= 3 {
                assert!(batch.size() > last);
            }
            last = batch.size();
            assert!(
                batch
                    .indices
                    .iter()
                    .all(|&v| (v as usize) < batch.vertices.len())
            );
            let mut sideburns = [0, 0];
            for p in starts {
                let [x, y, z] = p.map(f32::from_bits);
                assert!(y > 1.544 && y < 1.750 && x.abs() < 0.09 && z.abs() < 0.12);
                assert!(y > 1.621 || !(-0.007..0.025).contains(&z));
                assert!(z < 0.072 || y > 1.660);
                if y < 1.601 && z > 0.031 {
                    sideburns[usize::from(x > 0.)] += 1;
                }
            }
            assert!(sideburns.into_iter().all(|n| n > 90));
        }
    };
    check(mesh("Skin   |   Outer surface"), None);
    check(mesh("Skin   |   Outer surface"), Some(&fit));
    human_assembly::states::apply(
        &mut body,
        "fat/32",
        &std::fs::read(dir.join("fat/32.bin")).unwrap(),
    )
    .unwrap();
    check(&body.meshes[1652], Some(&fit));
}
