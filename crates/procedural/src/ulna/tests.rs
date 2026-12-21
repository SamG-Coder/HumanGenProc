use super::*;
use glam::Vec3;

#[test]
fn closed_outward_ulnae_in_source_order() {
    let meshes = generate();
    assert_eq!(meshes.len(), 2);
    for ((name, surface), (expected, count, order)) in meshes.into_iter().zip([
        ("Ulna - left", 29_252, 0xfd17_71eb_dab5_fc8d),
        ("Ulna - right", 31_252, 0x881b_701a_a724_55f5),
    ]) {
        assert_eq!(name, expected);
        assert_eq!(surface.vertices.len(), count);
        assert_eq!(surface.triangles.len(), 2 * count - 4);
        let ids = polygon_ids(&name, &surface);
        assert!(ids.into_iter().eq(0..surface.triangles.len() as u32));

        let mut edges = Vec::with_capacity(3 * surface.triangles.len());
        let mut volume = 0.;
        let mut signature = 0xcbf2_9ce4_8422_2325u64;
        for tri in surface.triangles {
            let [p, q, r] = tri.map(|i| Vec3::from(surface.vertices[i as usize]).as_dvec3());
            assert!((q - p).cross(r - p).length_squared() > 0.);
            volume += p.dot(q.cross(r)) / 6.;
            // A rolling checksum catches changes to winding or face ordering.
            for id in tri {
                signature = (signature ^ u64::from(id)).wrapping_mul(0x100_0000_01b3);
            }
            let [a, b, c] = tri;
            for (u, v) in [(a, b), (b, c), (c, a)] {
                edges.push((u.min(v), u.max(v), u < v));
            }
        }
        assert!(volume > 0.);
        assert_eq!(signature, order, "{name} triangle order");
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
fn compare_native_ulnae() {
    let body = crate::reference();
    let start = std::time::Instant::now();
    let both = generate();
    println!("ulna pair generated in {:?}", start.elapsed());
    for (name, surface) in both {
        let target = body.meshes.iter().find(|m| m.name == name).unwrap();
        assert_eq!(surface.vertices.len(), target.vertices.len());
        assert!(
            surface.triangles == target.triangles,
            "triangle order differs for {name}"
        );
        assert!(
            polygon_ids(&name, &surface) == target.polygon_indices,
            "polygon IDs differ for {name}"
        );
        let mut worst = 0.;
        let mut total = 0.;
        for (&a, &b) in surface.vertices.iter().zip(&target.vertices) {
            let mm = f64::from(Vec3::from(a).distance(b.into())) * 1000.;
            worst = f64::max(worst, mm);
            total += mm * mm;
        }
        let rms = (total / surface.vertices.len() as f64).sqrt();
        println!(
            "{name} {} vertices, {} triangles, RMS {rms:.8} mm, worst {worst:.8} mm",
            surface.vertices.len(),
            surface.triangles.len()
        );
        assert!(rms.is_finite() && worst < 0.001, "{name} error {worst} mm");
    }
}
