use super::generate;
use crate::Surface;
use glam::Vec3;
use std::collections::HashSet;
use std::sync::LazyLock;

static FOREFOOT: LazyLock<Vec<(String, Surface)>> = LazyLock::new(generate);

#[test]
fn paired_forefeet_are_closed_and_outward() {
    let all = &*FOREFOOT;
    assert_eq!(all.len(), 38);
    let mut names = HashSet::new();
    let (mut vertices, mut triangles) = (0, 0);
    for (name, mesh) in all {
        assert!(names.insert(name));
        assert!(!name.starts_with("middle foot phalanx 1 "));
        let side = if name.ends_with("left") { 1. } else { -1. };
        let mut volume = 0.;
        let mut edges = Vec::with_capacity(3 * mesh.triangles.len());
        for &triangle in &mesh.triangles {
            let [a, b, c] =
                triangle.map(|i| Vec3::from_array(mesh.vertices[i as usize]).as_dvec3());
            assert!(a.is_finite() && a.x * side > 0. && a.y > 0. && a.z > 0.);
            volume += a.dot(b.cross(c));
            let [i, j, k] = triangle;
            for (p, q) in [(i, j), (j, k), (k, i)] {
                assert_ne!(p, q);
                edges.push((p.min(q), p.max(q), p < q));
            }
        }
        assert!(volume > 0., "{name}");
        edges.sort_unstable();
        let mut previous = None;
        for pair in edges.chunks_exact(2) {
            let (a, b, direction) = pair[0];
            assert_ne!(previous, Some((a, b)), "{name}");
            previous = Some((a, b));
            assert_eq!(pair[1], (a, b, !direction), "{name}");
        }
        assert_eq!(mesh.triangles.len(), 2 * mesh.vertices.len() - 4);
        vertices += mesh.vertices.len();
        triangles += mesh.triangles.len();
    }
    assert_eq!((vertices, triangles), (434_444, 868_736));
}

// Recover the landmarks from the output, independently of the sculpt's
// internal indices, and repeat the measurements in audit_forefoot.py.
#[test]
fn left_third_metatarsal_growth_registration() {
    let (_, m3) = FOREFOOT
        .iter()
        .find(|(name, _)| name == "Metatarsal 3 - left")
        .unwrap();
    let points: Vec<_> = m3
        .vertices
        .iter()
        .map(|&v| Vec3::from_array(v) * 1000.)
        .collect();
    let start = Vec3::new(69. + 24., 38., 71.);
    let axis = Vec3::new(8., -28., 67.).normalize();
    let up = Vec3::X.cross(-axis).normalize();
    let medial = axis.cross(up);
    let distal = points
        .iter()
        .map(|v| v.dot(axis))
        .fold(f32::NEG_INFINITY, f32::max);
    let centre = start + axis * (distal - 28.38 - start.dot(axis)) + up * 2.7;
    let landmarks = [-axis, axis, up, -up, Vec3::ZERO].map(|direction| {
        let target = centre + direction * 2.97;
        let residual = |p: Vec3| (p - target).reject_from_normalized(medial).length();
        let &v = points
            .iter()
            .filter(|&&v| (v - centre).dot(medial) > 0.15)
            .min_by(|&&a, &&b| residual(a).total_cmp(&residual(b)))
            .unwrap();
        assert!(residual(v) < 0.001);
        v
    });
    assert!((distal - landmarks[4].dot(axis) - 28.38).abs() < 0.001);
    for (a, b, direction) in [(1, 0, axis), (2, 3, up)] {
        let chord = landmarks[a] - landmarks[b];
        assert!((chord.dot(direction) - 5.94).abs() < 0.001);
        assert!((chord.length() - 5.94).abs() < 0.001);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires the private frozen assembly"]
fn all_forefoot_meshes_match_frozen_assembly() {
    let reference = crate::reference();
    let start = std::time::Instant::now();
    let results = generate();
    eprintln!(
        "Generated {} forefoot surfaces in {:?}",
        results.len(),
        start.elapsed()
    );
    assert_eq!(results.len(), 38);
    let mut errors = Vec::new();
    let mut differences = 0;
    for (name, mesh) in results {
        let orig = reference.meshes.iter().find(|m| m.name == name).unwrap();
        assert_eq!(mesh.vertices.len(), orig.vertices.len(), "{name}");
        assert_eq!(mesh.triangles.len(), orig.triangles.len(), "{name}");
        assert!(
            orig.polygon_indices
                .iter()
                .enumerate()
                .all(|(i, &p)| p == i as u32 / 2),
            "{name}"
        );
        let mismatches = mesh
            .triangles
            .iter()
            .zip(&orig.triangles)
            .filter(|(a, b)| a != b)
            .count();
        differences += mismatches;
        let mut worst = (0, 0.);
        for (i, (&a, &b)) in mesh.vertices.iter().zip(&orig.vertices).enumerate() {
            let distance = Vec3::from_array(a).distance(Vec3::from_array(b)) * 1000.;
            if distance > worst.1 {
                worst = (i, distance)
            }
            errors.push(distance);
        }
        eprintln!(
            "{name}: triangles changed={mismatches} max mm={:.8} at {}",
            worst.1, worst.0
        );
    }
    errors.sort_unstable_by(f32::total_cmp);
    let n = errors.len();
    let rms = (errors.iter().map(|&e| f64::from(e).powi(2)).sum::<f64>() / n as f64).sqrt();
    let p95 = errors[n * 95 / 100];
    let max = errors[n - 1];
    eprintln!("{n} positions RMS {rms:.8} mm, p95 {p95:.8} mm, max {max:.8} mm");
    assert_eq!(differences, 0);
    assert!(max < 0.001);
}
