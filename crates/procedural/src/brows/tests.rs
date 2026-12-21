use super::*;

fn fixture() -> Mesh {
    // A closed forehead box and two open eyelids. Each front ring has a
    // fan of triangles so that only its rear rim is a boundary.
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    let canonical =
        |x: f64, y: f64, z: f64| [x as f32 / 1000., z as f32 / 1000., -y as f32 / 1000.];
    for y in [-104., -90.] {
        for (x, z) in [(-72., 1598.), (72., 1598.), (72., 1645.), (-72., 1645.)] {
            vertices.push(canonical(x, y, z));
        }
    }
    triangles.extend([[0, 1, 2], [0, 2, 3], [4, 6, 5], [4, 7, 6]]);
    for i in 0..4 {
        let j = (i + 1) % 4;
        triangles.extend([[i, i + 4, j], [j, i + 4, j + 4]]);
    }
    for side in [-1., 1.] {
        let start = vertices.len() as u32;
        for y in [-99., -101.] {
            for i in 0..42 {
                let a = std::f64::consts::TAU * f64::from(i) / 42.;
                vertices.push(canonical(
                    side * (31. + 14. * a.cos()),
                    y,
                    1595. + 4. * a.sin(),
                ));
            }
        }
        vertices.push(canonical(side * 31., -101., 1595.));
        for k in 0..42 {
            let (i, j) = (start + k, start + (k + 1) % 42);
            triangles.extend([
                [i, j, i + 42],
                [j, j + 42, i + 42],
                [i + 42, j + 42, start + 84],
            ]);
        }
    }
    Mesh {
        name: String::new(),
        layer: String::new(),
        normals: Vec::new(),
        original_vertices: vertices.len(),
        original_triangles: triangles.len(),
        original_slots: 1,
        material_slots: vec![0; triangles.len()],
        polygon_indices: (0..triangles.len() as u32).collect(),
        materials: vec![None],
        vertices,
        triangles,
    }
}

#[test]
fn reconstructs_six_attached_regions_without_reference_data() {
    let mesh = fixture();
    let hair = generate(&mesh).unwrap();
    assert_eq!(hair.len(), 6);
    for (region, expected) in hair.iter().zip([78, 125, 408, 78, 125, 424]) {
        let pigment = if region.points == 9 { 0.70 } else { 0.76 };
        assert_eq!(melanin(&region.name), Some(pigment));
        assert_eq!(region.anchors.len(), expected);
        assert_eq!(region.weights.len(), expected);
        assert_eq!(region.positions.len(), expected * region.points);
        assert_eq!(region.radii.len(), region.positions.len());
        for (i, ids) in region.anchors.iter().enumerate() {
            assert!(mesh.triangles.contains(ids));
            let vertices = ids.map(|id| DVec3::from(mesh.vertices[id as usize].map(f64::from)));
            let w = DVec3::from(region.weights[i].map(f64::from));
            let root = vertices[0] * w.x + vertices[1] * w.y + vertices[2] * w.z;
            let start = i * region.points;
            assert!(root.distance(DVec3::from(region.positions[start].map(f64::from))) < 1e-6);
            assert!(
                region.radii[start..start + region.points]
                    .windows(2)
                    .all(|r| r[0] > r[1] && r[1] > 0.)
            );
        }
    }
    let replay = generate(&mesh).unwrap();
    for (a, b) in hair.iter().zip(&replay) {
        assert_eq!(a.positions, b.positions);
        assert_eq!(a.radii, b.radii);
    }
}

#[test]
fn all_roots_follow_the_host_surface() {
    let mut mesh = fixture();
    let rest = generate(&mesh).unwrap();
    for p in &mut mesh.vertices {
        p[2] += 0.004;
    }
    let moved = generate(&mesh).unwrap();
    for (a, b) in rest.iter().zip(&moved) {
        for i in (0..a.positions.len()).step_by(a.points) {
            let delta = b.positions[i][2] - a.positions[i][2];
            assert!((delta - 0.004).abs() < 1e-6);
        }
    }
}

#[test]
fn rejects_missing_margins_and_invalid_indices() {
    let mut mesh = fixture();
    mesh.triangles.pop();
    assert!(generate(&mesh).is_err());
    mesh.triangles.push([0, 1, u32::MAX]);
    assert!(generate(&mesh).is_err());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires private frame 240 assembly"]
fn compare_every_brow_and_lash_to_the_original_groom() {
    let source = crate::reference();
    let skin = source
        .meshes
        .iter()
        .find(|m| m.layer.starts_with("T09"))
        .unwrap();
    let start = std::time::Instant::now();
    let generated = generate(skin).unwrap();
    println!("Brow and eyelash generation {:?}", start.elapsed());
    let mut count = 0;
    let mut sum = 0.;
    let mut maximum = 0_f64;
    for bank in generated {
        let original = source.hair.iter().find(|h| h.name == bank.name).unwrap();
        assert_eq!(bank.points, original.points);
        assert_eq!(bank.positions.len(), original.positions.len());
        assert_eq!(bank.weights.len(), original.weights.len());
        let mut worst = 0_f64;
        let mut square = 0.;
        let mut exact = 0;
        let wrong = bank
            .anchors
            .iter()
            .zip(&original.anchors)
            .filter(|(a, b)| a != b)
            .count();
        let max_weight = bank
            .weights
            .iter()
            .flatten()
            .zip(original.weights.iter().flatten())
            .map(|(a, b)| (a - b).abs())
            .fold(0_f32, f32::max);
        let different = bank
            .radii
            .iter()
            .zip(&original.radii)
            .filter(|(a, b)| a != b)
            .count();
        for (a, b) in bank.positions.iter().zip(&original.positions) {
            let error =
                DVec3::from(a.map(f64::from)).distance(DVec3::from(b.map(f64::from))) * 1000.;
            exact += usize::from(a.map(f32::to_bits) == b.map(f32::to_bits));
            worst = worst.max(error);
            square += error * error;
        }
        count += bank.positions.len();
        sum += square;
        maximum = maximum.max(worst);
        println!(
            "{} {} strands, {} points, {exact} bit-identical, {wrong} wrong anchors, {different} radii differ, max weight delta {max_weight}, RMS {:.9} mm, max {worst:.9} mm",
            bank.name,
            bank.anchors.len(),
            bank.positions.len(),
            (square / bank.positions.len() as f64).sqrt()
        );
        assert_eq!(bank.anchors, original.anchors);
        assert_eq!(bank.radii, original.radii);
        assert!(max_weight < 0.000_005);
    }
    println!(
        "{count} points, RMS {:.9} mm, max {maximum:.9} mm",
        (sum / count as f64).sqrt()
    );
    assert_eq!(count, 11_548);
    assert!((sum / count as f64).sqrt() <= 0.000_02);
    assert!(maximum <= 0.000_25);
}
