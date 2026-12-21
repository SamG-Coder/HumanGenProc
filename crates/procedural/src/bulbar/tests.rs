use super::*;
use std::f64::consts::{PI, TAU};

fn mesh(vertices: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>) -> Mesh {
    Mesh {
        original_vertices: vertices.len(),
        original_triangles: triangles.len(),
        original_slots: 0,
        name: String::new(),
        layer: String::new(),
        normals: vec![],
        vertices,
        triangles,
        polygon_indices: vec![],
        material_slots: vec![],
        materials: vec![],
    }
}

// A sphere missing the front 30 degree cap, with no captured coordinates.
fn open_sphere() -> Mesh {
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    let r = 0.0119;
    let index = |j, i| (j * RIM + i % RIM) as u32;
    for j in 0..15 {
        let theta = (j + 3) as f64 * PI / 18.;
        for i in 0..RIM {
            let phi = TAU * ((i as f64 + 0.5) / RIM as f64 - 0.5);
            vertices.push([
                (r * theta.sin() * phi.cos()) as f32,
                (r * theta.sin() * phi.sin()) as f32,
                (r * theta.cos()) as f32,
            ]);
            let a = index(j, i);
            let d = index(j, i + 1);
            if j == 14 {
                triangles.push([a, index(15, 0), d]);
            } else {
                let b = index(j + 1, i);
                let c = index(j + 1, i + 1);
                triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
    }
    vertices.push([0., 0., -r as f32]);
    mesh(vertices, triangles)
}

#[test]
fn wraps_from_limbus_to_equator_with_outward_winding() {
    let mut sphere = open_sphere();
    let shell = generate(&sphere).unwrap();
    assert_eq!(shell.vertices.len(), COUNT);
    assert_eq!(shell.triangles.len(), 2 * WIDTH * BANDS);
    assert_eq!(shell.triangles[0], [0, 256, 257]);
    assert_eq!(shell.triangles[2 * WIDTH - 1], [255, 256, 0]);
    assert!(shell.vertices[..WIDTH].iter().all(|p| p[2] > 0.010));
    assert!(
        shell.vertices[BANDS * WIDTH..]
            .iter()
            .all(|p| p[2].abs() < 1e-8)
    );
    for triangle in &shell.triangles {
        let [a, b, c] = triangle.map(|i| glam::Vec3::from(shell.vertices[i as usize]));
        assert!((b - a).cross(c - a).dot(a) > 0.);
    }
    sphere.triangles.reverse();
    for face in &mut sphere.triangles {
        face.swap(0, 1);
    }
    let reversed = generate(&sphere).unwrap();
    assert_eq!(reversed.triangles, shell.triangles);
    assert_eq!(reversed.vertices, shell.vertices);
}

#[test]
fn drape_preserves_outermost_support_and_smooths_neighbours() {
    let sphere = open_sphere();
    let iris = mesh(vec![[-0.005, 0., 0.008], [0.005, 0., 0.008]], vec![]);
    let cornea = mesh(vec![[0., 0., 0.0119]], vec![]);
    let support = |x| {
        mesh(
            vec![[x, -0.003, -0.001], [x, 0.003, -0.001], [x, 0., 0.003]],
            vec![[0, 1, 2]],
        )
    };
    let outer = support(0.013);
    let inner = support(0.012);
    let beyond = support(0.026);
    let behind = support(-0.006);
    let shell =
        generate_with_support(&sphere, &iris, &cornea, [&inner, &beyond, &outer, &behind]).unwrap();
    let equator = &shell.vertices[BANDS * WIDTH..];
    let x = equator[WIDTH / 2 - SUBDIVISIONS / 2][0];
    assert!(x > 0.013 && x < 0.014);
    assert!(equator[0][0] > -0.0121);
    let mut impulse = vec![0.; COUNT];
    impulse[0] = 1.;
    let smooth = blur(&impulse);
    assert!(smooth[WIDTH - 1] > 0.);
    assert_eq!(smooth[WIDTH - 1], smooth[1]);
    assert_eq!(smooth[COUNT - 1], 0.);
}

#[test]
fn rejects_invalid_scleral_support() {
    let mut globe = open_sphere();
    globe.triangles.push(globe.triangles[0]);
    assert!(generate(&globe).is_err());
    globe.triangles.pop();
    globe.triangles[0][0] = u32::MAX;
    assert!(generate(&globe).is_err());
    let mut globe = open_sphere();
    globe.vertices[1][0] = f32::NAN;
    assert!(generate(&globe).is_err());
    assert!(generate(&mesh(vec![], vec![])).is_err());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires private original rest assembly"]
fn compare_native_bulbar_surfaces() {
    let body = crate::reference();
    for side in ["l", "r"] {
        let part = |name: &str| {
            let full = format!("{name}.{side}");
            body.meshes.iter().find(|m| m.name == full).unwrap()
        };
        let reference = part("Bulbar conjunctiva estimate");
        let sclera = part("Sclera");
        let muscles = ["Medial", "Lateral", "Superior", "Inferior"]
            .map(|name| part(&format!("{name} rectus muscle")));
        let now = std::time::Instant::now();
        let generated =
            generate_with_support(sclera, part("Iris"), part("Cornea"), muscles).unwrap();
        println!("supported build: {:?}", now.elapsed());
        for (mode, shell) in [
            ("with support", generated),
            ("sclera only", generate(sclera).unwrap()),
        ] {
            assert_eq!(shell.vertices.len(), reference.vertices.len());
            assert_eq!(shell.triangles.len(), reference.triangles.len());
            let mut error: Vec<_> = shell
                .vertices
                .iter()
                .zip(&reference.vertices)
                .map(|(&a, &b)| glam::Vec3::from(a).distance(b.into()) * 1000.)
                .collect();
            error.sort_by(f32::total_cmp);
            let n = error.len();
            let rms = (error.iter().map(|x| x * x).sum::<f32>() / n as f32).sqrt();
            let mismatches = shell
                .triangles
                .iter()
                .zip(&reference.triangles)
                .filter(|(a, b)| a != b)
                .count();
            println!(
                "{side} {mode}: RMS {rms:.7} mm p50 {:.7} p95 {:.7} p99 {:.7} max {:.7} mm, different triangles {mismatches}",
                error[n / 2],
                error[n * 95 / 100],
                error[n * 99 / 100],
                error[n - 1]
            );
            if mode == "with support" {
                assert_eq!(mismatches, 0);
                assert!(error[n - 1] < 0.001 && rms < 0.00015);
            } else {
                assert!(error[n - 1] < 2.1 && rms < 0.6);
            }
        }
    }
}
