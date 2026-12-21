use super::*;
use std::collections::HashSet;

#[test]
fn hands_have_closed_outward_surfaces_in_canonical_metres() {
    let bones = hands();
    let mut names = HashSet::new();
    let mut counts = [0; 3];
    let mut wrist_top = [0.0_f32; 4];
    for (name, surface) in &bones {
        assert!(names.insert(name));
        let left = name.ends_with(" - left");
        assert!(left || name.ends_with(" - right"));
        let mut edges = HashSet::with_capacity(surface.triangles.len() * 3);
        let mut volume = 0.;
        let origin = DVec3::from(surface.vertices[0].map(f64::from));
        let mut top = 0_f32;
        for &[x, y, z] in &surface.vertices {
            assert!(
                (0.19..0.34).contains(&x.abs()) && (x > 0.) == left,
                "{name}"
            );
            assert!((0.63..0.86).contains(&y) && z.abs() < 0.08, "{name}");
            top = top.max(y);
        }
        match name.as_str() {
            "Lunate - left" => wrist_top[0] = top,
            "Lunate - right" => wrist_top[1] = top,
            "Scaphoid - right" => wrist_top[2] = top,
            "Scaphoid - left" => wrist_top[3] = top,
            _ => {}
        }
        for &[a, b, c] in &surface.triangles {
            let [p, q, r] = [a, b, c]
                .map(|i| DVec3::from(surface.vertices[i as usize].map(f64::from)) - origin);
            let normal = (q - p).cross(r - p);
            assert!(normal.length_squared() > 0., "{name}");
            volume += p.dot(normal);
            for pair in [(a, b), (b, c), (c, a)] {
                assert!(edges.insert(pair), "{name}");
            }
        }
        assert!(volume > 0., "{name}");
        assert!(
            edges.iter().all(|&(a, b)| edges.contains(&(b, a))),
            "{name}"
        );
        let ids = polygon_ids(name, surface);
        assert_eq!(ids.len(), surface.triangles.len());
        assert!(ids.windows(2).all(|w| w[1] == w[0] || w[1] == w[0] + 1));
        let faces = 1 + ids.last().unwrap();
        counts[0] += surface.vertices.len();
        counts[1] += surface.triangles.len();
        counts[2] += faces as usize;
    }
    assert_eq!(names.len(), 54);
    assert_eq!(counts, [246_636, 493_056, 248_352]);
    assert!((0.0032..0.0035).contains(&(wrist_top[0] - wrist_top[1])));
    assert!((0.0012..0.0015).contains(&(wrist_top[2] - wrist_top[3])));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
#[ignore = "uses the private frozen assembly for comparison only"]
fn compare_hands_with_frozen_assembly() {
    let reference = crate::reference();
    let expected: Vec<_> = reference
        .meshes
        .iter()
        .filter(|m| m.layer == "Hand")
        .collect();
    let generated = hands();
    assert_eq!(expected.len(), generated.len());
    let mut distances = Vec::new();
    for ((name, surface), source) in generated.into_iter().zip(expected) {
        assert_eq!(source.name, name);
        assert!(
            surface.triangles == source.triangles,
            "triangle order changed for {name}"
        );
        assert!(
            polygon_ids(&name, &surface) == source.polygon_indices,
            "face order changed for {name}"
        );
        assert_eq!(surface.vertices.len(), source.vertices.len());
        for (p, q) in surface.vertices.iter().zip(&source.vertices) {
            let mm = 1000. * glam::Vec3::from(*p).distance(glam::Vec3::from(*q));
            assert!(mm < 0.0005, "{name} deviates by {mm} mm");
            distances.push(mm);
        }
    }
    distances.sort_by(f32::total_cmp);
    let n = distances.len();
    let rms = (distances.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / n as f64).sqrt();
    println!(
        "Hand vertices {n} RMS {rms:.8} mm p95 {:.8} mm max {:.8} mm",
        distances[n * 95 / 100],
        distances[n - 1]
    );
}
