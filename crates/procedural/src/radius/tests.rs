use super::*;

#[test]
fn closed_outward_radii() {
    let both = generate();
    assert_eq!(both.len(), 2);
    for ((name, surface), (expected, count)) in both
        .into_iter()
        .zip([("Radius - left", 52_418), ("Radius - right", 33_826)])
    {
        assert_eq!(name, expected);
        assert_eq!(surface.vertices.len(), count);
        assert_eq!(surface.triangles.len(), 2 * count - 4);
        let ids = polygon_ids(&name, &surface);
        assert_eq!(ids.len(), surface.triangles.len());
        let mut counts = vec![0; if name == LEFT { 52_416 } else { 33_936 }];
        for id in ids {
            counts[id as usize] += 1;
        }
        for (id, &count) in counts.iter().enumerate() {
            let fan = name == RIGHT && (id < right::N || id >= counts.len() - right::N);
            assert_eq!(count, if fan { 1 } else { 2 });
        }
        let mut edges = Vec::with_capacity(3 * surface.triangles.len());
        let mut volume = 0.;
        for tri in surface.triangles {
            let [a, b, c] =
                tri.map(|i| glam::Vec3::from_array(surface.vertices[i as usize]).as_dvec3());
            assert!((b - a).cross(c - a).length_squared() > 0.);
            volume += a.dot(b.cross(c)) / 6.;
            let [a, b, c] = tri;
            for (u, v) in [(a, b), (b, c), (c, a)] {
                edges.push((u.min(v), u.max(v), u < v));
            }
        }
        assert!(volume > 0.);
        edges.sort_unstable();
        for pair in edges.chunks_exact(2) {
            let (a, b, forward) = pair[0];
            assert!(!forward);
            assert_eq!(pair[1], (a, b, true));
        }
    }
}

#[test]
#[ignore = "requires the private frame-240 assembly"]
fn compare_native_radii() {
    let body = crate::reference();
    let time = std::time::Instant::now();
    let both = generate();
    println!("radius pair generated in {:?}", time.elapsed());
    for (name, surface) in both {
        let target = body.meshes.iter().find(|m| m.name == name).unwrap();
        assert_eq!(surface.vertices.len(), target.vertices.len());
        assert_eq!(surface.triangles.len(), target.triangles.len());
        assert!(
            surface.triangles == target.triangles,
            "triangle indices differ for {name}"
        );
        assert!(
            polygon_ids(&name, &surface) == target.polygon_indices,
            "polygon IDs differ for {name}"
        );
        let mut worst = 0.;
        let mut sum = 0.;
        for (&a, &b) in surface.vertices.iter().zip(&target.vertices) {
            let mm = f64::from(glam::Vec3::from_array(a).distance(b.into())) * 1000.;
            worst = f64::max(worst, mm);
            sum += mm * mm;
        }
        let rms = (sum / surface.vertices.len() as f64).sqrt();
        println!(
            "{name} {} vertices, {} triangles, RMS {rms:.7} mm, worst {worst:.7} mm",
            surface.vertices.len(),
            surface.triangles.len()
        );
        assert!(rms.is_finite() && worst < 0.0005, "{name} error {worst} mm");
    }
}
