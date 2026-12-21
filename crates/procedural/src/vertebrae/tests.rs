use super::*;
use glam::Vec3;

#[test]
fn surfaces_are_closed_and_outward() {
    let levels = generate_with_polygons();
    assert_eq!(levels.len(), 23);
    let counts = [21_996, 21_996, 28_246, 28_245, 28_246];
    for (i, (name, mesh, ids)) in levels.iter().enumerate() {
        assert_eq!(mesh.triangles.len(), ids.len());
        assert_eq!(ids[0], 0);
        assert!(ids.windows(2).all(|w| w[0] == w[1] || w[0] + 1 == w[1]));
        assert!(ids.windows(3).all(|w| w[0] != w[2]));
        if i < 5 {
            assert_eq!(*name, format!("C{}", i + 3));
            assert_eq!(mesh.vertices.len(), counts[i]);
            // The spinal canal and paired transverse foramina give genus 3.
            assert_eq!(mesh.triangles.len(), mesh.vertices.len() * 2 + 8);
            let y0 = cervical::Cervical::new(i).z0 as f32 / 1000.;
            for &[x, y, z] in &mesh.vertices {
                assert!(x.abs() < 0.036 && (y - y0).abs() < 0.014);
                assert!((-0.083..0.012).contains(&z));
            }
            assert_eq!(ids.last().copied(), Some(mesh.triangles.len() as u32 - 1));
        } else if name == "Sacrum" {
            assert_eq!(mesh.vertices.len(), 38_968);
            assert_eq!(mesh.triangles.len(), 78_000);
            assert_eq!(ids.last(), Some(&77_999));
            assert!(mesh.vertices.iter().all(|&[x, y, z]| x.abs() < 0.052
                && (0.895..1.008).contains(&y)
                && (-0.116..0.).contains(&z)));
        } else if i >= 17 {
            let level = i - 17;
            assert_eq!(*name, format!("L{}", level + 1));
            let count = [22_673, 24_198, 25_798, 26_522, 25_352][level];
            assert_eq!(mesh.vertices.len(), count);
            assert_eq!(mesh.triangles.len(), 2 * count);
            assert!(mesh.vertices.iter().all(|&[x, y, z]| x.abs() < 0.045
                && (0.995..1.162).contains(&y)
                && (-0.079..0.007).contains(&z)));
        } else {
            let level = i - 4;
            assert_eq!(*name, format!("T{level}"));
            let count = if level == 11 { 28_699 } else { 28_700 };
            assert_eq!(mesh.vertices.len(), count);
            assert_eq!(mesh.triangles.len(), 2 * count);
            assert!(mesh.vertices.iter().all(|&[x, y, z]| x.abs() < 0.041
                && (1.15..1.455).contains(&y)
                && (-0.103..0.).contains(&z)));
        }
        let mut edges = Vec::with_capacity(3 * mesh.triangles.len());
        let mut volume6 = 0.;
        for &[a, b, c] in &mesh.triangles {
            let [x, y, z] = [a, b, c].map(|j| Vec3::from(mesh.vertices[j as usize]).as_dvec3());
            assert!((y - x).cross(z - x).length_squared() > 0.);
            volume6 += x.dot(y.cross(z));
            for (i, j) in [(a, b), (b, c), (c, a)] {
                edges.push((i.min(j), i.max(j), i < j));
            }
        }
        assert!(volume6 > 0., "{name} has incorrect winding");
        edges.sort_unstable();
        for edge in edges.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
            assert_eq!(edge.len(), 2, "{name} non-manifold edge");
            assert_ne!(edge[0].2, edge[1].2, "{name} inconsistent winding");
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires private .local/assembly"]
fn frozen_vertebrae() {
    let assembly = crate::reference();
    for (name, mesh, ids) in generate_with_polygons() {
        let expected = assembly.meshes.iter().find(|m| m.name == name).unwrap();
        assert_eq!(expected.layer, "Spine");
        assert_eq!(mesh.vertices.len(), expected.vertices.len(), "{name}");
        assert_eq!(mesh.triangles.len(), expected.triangles.len(), "{name}");
        assert_eq!(mesh.triangles.len(), expected.polygon_indices.len());
        for (i, tri) in mesh.triangles.iter().enumerate() {
            assert_eq!(*tri, expected.triangles[i], "{name} triangle {i}");
            assert_eq!(expected.polygon_indices[i], ids[i], "{name} polygon {i}");
        }
        let mut squared = 0.;
        let mut peak = 0f64;
        for (&p, &q) in mesh.vertices.iter().zip(&expected.vertices) {
            let mm = Vec3::from(p).as_dvec3().distance(Vec3::from(q).as_dvec3()) * 1_000.;
            assert!(mm.is_finite(), "{name}");
            squared += mm * mm;
            peak = peak.max(mm);
        }
        let rms = (squared / mesh.vertices.len() as f64).sqrt();
        eprintln!(
            "{name} {} vertices, {} triangles, RMS {rms:.8} mm, max {peak:.8} mm",
            mesh.vertices.len(),
            mesh.triangles.len()
        );
        assert!(peak < 0.001 && rms < 0.0002, "{name} displaced vertex");
    }
}
