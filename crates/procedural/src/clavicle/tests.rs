use super::{generate, polygon_ids};
use glam::DVec3;
use std::collections::HashMap;

#[test]
fn closed_clavicles_in_standing_pose() {
    let pair = generate();
    assert_eq!(pair.len(), 2);
    for ((name, mesh), (side, vertices, triangles, sign, volume_mm3, area_mm2)) in
        pair.into_iter().zip([
            ("left", 47_090, 94_176, 1., 31_779.97, 9_560.87),
            ("right", 51_634, 103_264, -1., 39_498.03, 10_557.45),
        ])
    {
        assert_eq!(name, format!("Clavicle - {side}"));
        assert_eq!(mesh.vertices.len(), vertices);
        assert_eq!(mesh.triangles.len(), triangles);
        let ids = polygon_ids(&name, &mesh);
        let polygons = if side == "left" { 47_196 } else { 51_744 };
        assert_eq!(ids.len(), triangles);
        assert_eq!(ids.first(), Some(&0));
        assert_eq!(ids.last(), Some(&(polygons - 1)));
        assert!(
            ids.windows(2)
                .all(|pair| pair[1] == pair[0] || pair[1] == pair[0] + 1)
        );
        assert!(ids.chunk_by(|a, b| a == b).all(|group| group.len() <= 2));
        for &[x, y, z] in &mesh.vertices {
            assert!((0.016..0.158).contains(&(x * sign)));
            assert!((1.40..1.46).contains(&y));
            assert!((-0.021..0.09).contains(&z));
        }
        let mut edges = HashMap::<_, (usize, i32)>::new();
        let mut volume = 0.;
        let mut area = 0.;
        for &[a, b, c] in &mesh.triangles {
            for (i, j) in [(a, b), (b, c), (c, a)] {
                let entry = edges.entry((i.min(j), i.max(j))).or_default();
                entry.0 += 1;
                entry.1 += if i < j { 1 } else { -1 };
            }
            let [a, b, c] =
                [a, b, c].map(|i| DVec3::from_array(mesh.vertices[i as usize].map(f64::from)));
            let normal = (b - a).cross(c - a);
            assert!(normal.length_squared() > 0.);
            area += normal.length() / 2.;
            volume += a.dot(b.cross(c)) / 6.;
        }
        assert_eq!(vertices + triangles, edges.len() + 2);
        assert!(edges.values().all(|&e| e == (2, 0)));
        // Signed volume also checks outward winding. The area is sensitive
        // to missing cortical relief even when the gross dimensions match.
        assert!(
            (volume * 1.0e9 - volume_mm3).abs() < 0.1,
            "{name} volume {} mm3",
            volume * 1.0e9
        );
        assert!(
            (area * 1.0e6 - area_mm2).abs() < 0.1,
            "{name} area {} mm2",
            area * 1.0e6
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires private frame-240 assembly"]
fn compare_frozen_clavicles() {
    let assembly = crate::reference();
    for (name, mesh) in generate() {
        let reference = assembly.meshes.iter().find(|m| m.name == name).unwrap();
        assert_eq!(mesh.vertices.len(), reference.vertices.len());
        assert_eq!(mesh.triangles.len(), reference.triangles.len());
        assert!(
            polygon_ids(&name, &mesh) == reference.polygon_indices,
            "{name} polygon indices"
        );
        let diff = mesh
            .triangles
            .iter()
            .zip(&reference.triangles)
            .filter(|(a, b)| a != b)
            .count();
        let mut worst = 0.0_f64;
        let mut sum = 0.0;
        let mut index = 0;

        for (i, (&a, &b)) in mesh.vertices.iter().zip(&reference.vertices).enumerate() {
            let d =
                (DVec3::from_array(a.map(f64::from)) - DVec3::from_array(b.map(f64::from))) * 1000.;
            let mm = d.length();
            if mm > worst {
                worst = mm;
                index = i;
            }
            sum += mm * mm;
        }
        let rms = (sum / mesh.vertices.len() as f64).sqrt();
        eprintln!(
            "{name} max {worst:.8} mm at {index} RMS {rms:.8} mm. Triangle mismatches {diff}."
        );
        assert_eq!(diff, 0);
        // Allow single-precision rounding during frame-240 pose evaluation.
        assert!(rms < 0.00015 && worst < 0.00030);
    }
}
