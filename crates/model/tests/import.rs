//! Only the two pivot landmarks come from Blender. The triangle and rotation
//! are asymmetric conversion probes, not a knee range or a tissue measurement.

use human_model::import::{import_study_patch, metres_to_study, study_to_metres};
use human_model::{Patch, Strand};

const NODES: &str = include_str!("../../../research/reference/PSN511-motion/checks/nodes.csv");

fn pivot(prefix: &str) -> [f64; 3] {
    // Exact unquoted row prefixes, then the three numeric head fields only.
    // The remaining columns include quoted notes and are intentionally opaque.
    let mut hits = NODES.lines().filter_map(|r| r.strip_prefix(prefix));
    let mut fields = hits.next().unwrap().split(',');
    assert!(hits.next().is_none());
    std::array::from_fn(|_| fields.next().unwrap().parse().unwrap())
}

fn left() -> [f64; 3] {
    pivot("M | Knee.L,joint,Femur - left,,")
}

fn close_mm(actual: [f32; 3], expected: [f64; 3]) {
    let measured = metres_to_study(actual);
    for (a, b) in measured.into_iter().zip(expected) {
        assert!(
            (a - b).abs() < 0.0001,
            "{measured:?} expected {expected:?} mm"
        );
    }
}

fn offset([x, y, z]: [f64; 3]) -> [f64; 3] {
    let [a, b, c] = left();
    [a + x, b + y, c + z]
}

fn raw_fixture() -> Patch {
    let point = |v| offset(v).map(|p| p as f32);
    Patch {
        vertices: vec![
            point([1., -8., -5.]),
            point([9., -8., -5.]),
            point([1., -8., 7.]),
        ],
        triangles: vec![[0, 1, 2]],
        strands: vec![Strand {
            id: 17,
            triangle: 0,
            weights: [0.5, 0.25, 0.25],
            points: vec![point([3., -8., -2.]), point([3., -12., -2.])],
        }],
    }
}

#[test]
fn pinned_pivots_keep_asymmetry_and_metres() {
    let right = pivot("M | Knee.R,joint,Femur - right,,");
    let l = study_to_metres(left()).unwrap();
    let r = study_to_metres(right).unwrap();
    assert_eq!(l, [0.081, 0.479581062_f64 as f32, -0.007235411]);
    assert_eq!(r, [-0.081, 0.478516861_f64 as f32, -0.00536024]);
    close_mm(l, left());
    close_mm(r, right);
    for bad in [f64::NAN, f64::INFINITY, f64::MAX] {
        assert!(study_to_metres([0., bad, 0.]).is_err());
    }
}

#[test]
fn right_handed_rotation_keeps_the_root_attached() {
    let mut patch = import_study_patch(raw_fixture()).unwrap();
    let rest = patch.clone();
    let [a, b, c] = patch.vertices[..] else {
        unreachable!()
    };
    // The raw normal faces -Y, so canonical winding must face +Z.
    assert!((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) > 0.);
    let [px, _, pz] = study_to_metres(left()).unwrap();
    // +90 degrees around canonical Y is +90 around study Z.
    for turn in 0..4 {
        let points = patch.strands.iter_mut().flat_map(|s| &mut s.points);
        for p in patch.vertices.iter_mut().chain(points) {
            let [x, y, z] = *p;
            *p = [px + (z - pz), y, pz - (x - px)];
        }
        patch.validate().unwrap();
        if turn == 0 {
            close_mm(patch.vertices[1], offset([8., 9., -5.]));
            close_mm(patch.strands[0].points[0], offset([8., 3., -2.]));
            close_mm(patch.strands[0].points[1], offset([12., 3., -2.]));
            assert!((patch.strands[0].length_mm() - 4.).abs() < 0.0001);
        }
    }
    let all_points = |p: Patch| {
        p.vertices
            .into_iter()
            .chain(p.strands.into_iter().flat_map(|s| s.points))
    };
    for (actual, initial) in all_points(patch).zip(all_points(rest)) {
        close_mm(actual, metres_to_study(initial));
    }
}

#[test]
fn reject_detached_or_invalid_anchors() {
    let mut raw = raw_fixture();
    raw.strands[0].points[0][1] += 0.06;
    assert!(import_study_patch(raw).unwrap_err().contains("drift"));
    let mut raw = raw_fixture();
    raw.strands[0].triangle = 1;
    assert!(
        import_study_patch(raw)
            .unwrap_err()
            .contains("Missing anchor")
    );
    let mut raw = raw_fixture();
    raw.strands[0].weights = [0.5, 0.5, 0.25];
    assert!(
        import_study_patch(raw)
            .unwrap_err()
            .contains("Invalid barycentric")
    );
}
