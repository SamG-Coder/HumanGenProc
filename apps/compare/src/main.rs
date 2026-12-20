use human_assembly::{Assembly, Mesh, load_reader};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::BufReader, path::Path};

const WIDTH: usize = 1024;
const HEIGHT: usize = 1920;
const REFERENCE: &str = include_str!("../../../tools/depth/baseline.json");
type Point = [f64; 3];

fn project([x, y, z]: [f32; 3], side: bool) -> Point {
    let (u, d) = if side { (-z, -x) } else { (x, -z) };
    let p = [u * 1000. + 512., 1820. - y * 1000., d * 1000.];
    assert!(
        (0.0..WIDTH as f32).contains(&p[0])
            && (0.0..HEIGHT as f32).contains(&p[1])
            && p[2].is_finite(),
        "invalid or clipped point"
    );
    p.map(f64::from)
}

fn raster(depth: &mut [f32], [a, b, c]: [Point; 3]) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let ex = c[0] - a[0];
    let ey = c[1] - a[1];
    let area = dx * ey - dy * ex;
    if area.abs() < 1e-12 {
        return;
    }
    // Coordinates have already been checked against the viewport bounds.
    let bounds = |axis: usize| {
        let lo = a[axis].min(b[axis]).min(c[axis]);
        let hi = a[axis].max(b[axis]).max(c[axis]);
        (lo - 0.5).ceil() as usize..(hi + 0.5).floor() as usize
    };
    let cols = bounds(0);
    for y in bounds(1) {
        for x in cols.clone() {
            let u = x as f64 + 0.5 - a[0];
            let v = y as f64 + 0.5 - a[1];
            let wb = (u * ey - v * ex) / area;
            let wc = (dx * v - dy * u) / area;
            if wb >= -1e-12 && wc >= -1e-12 && wb + wc <= 1. + 1e-12 {
                let z = a[2] + wb * (b[2] - a[2]) + wc * (c[2] - a[2]);
                let k = y * WIDTH + x;
                depth[k] = depth[k].min(z as f32);
            }
        }
    }
}

fn draw_mesh(depth: &mut [f32], mesh: &Mesh, side: bool) {
    let verts: Vec<_> = mesh.vertices.iter().map(|&p| project(p, side)).collect();
    for tri in &mesh.triangles {
        raster(depth, tri.map(|i| verts[i as usize]));
    }
}

fn measure(depth: &[f32], reference: &Value) -> Value {
    let mut samples: Vec<_> = depth.iter().copied().filter(|z| z.is_finite()).collect();
    let n = samples.len();
    assert!(n > 0, "empty projection");
    samples.sort_unstable_by(f32::total_cmp);
    let median = (f64::from(samples[(n - 1) / 2]) + f64::from(samples[n / 2])) / 2.;
    let depths = [f64::from(samples[0]), median, f64::from(samples[n - 1])];
    let covered = depth[570 * WIDTH..1420 * WIDTH]
        .iter()
        .filter(|z| z.is_finite())
        .count();
    let occupied_delta = n.abs_diff(reference["occupied_px"].as_u64().unwrap() as usize);
    let covered_delta =
        covered.abs_diff(reference["covered_occupied_px"].as_u64().unwrap() as usize);
    let errors: [f64; 3] =
        std::array::from_fn(|i| (depths[i] - reference["depth_mm"][i].as_f64().unwrap()).abs());

    let pass = occupied_delta == 0 && covered_delta == 0 && errors.iter().all(|&d| d <= 0.001);
    json!({"occupied_px":n,"occupied_delta_px":occupied_delta,"covered_delta_px":covered_delta,"depth_delta_mm":errors,"pass":pass})
}

fn check_roots(body: &Assembly) -> f64 {
    let vertices = &body
        .meshes
        .iter()
        .find(|m| m.name == "Skin   |   Outer surface")
        .unwrap()
        .vertices;
    let mut worst = 0.0f64;
    for group in &body.hair {
        assert_eq!(group.anchors.len() * group.points, group.positions.len());
        assert_eq!(group.anchors.len(), group.weights.len());
        for (i, ids) in group.anchors.iter().enumerate() {
            let predicted = |axis: usize| {
                ids.iter()
                    .zip(group.weights[i])
                    .map(|(&idx, w)| f64::from(vertices[idx as usize][axis]) * f64::from(w))
                    .sum::<f64>()
            };
            let root = group.positions[i * group.points];
            let drift = (0..3)
                .map(|axis| (predicted(axis) - f64::from(root[axis])).powi(2))
                .sum::<f64>()
                .sqrt()
                * 1000.;
            assert!(
                drift.is_finite() && drift <= 0.001,
                "{} root {i} drift {drift} mm",
                group.name
            );
            worst = worst.max(drift);
        }
    }
    worst
}

fn compare(body: &Assembly) -> Value {
    let reference: Value = serde_json::from_str(REFERENCE).unwrap();
    let mut groups = BTreeMap::new();
    let mut vertices = 0;
    let mut polygons = 0;
    let mut triangles = 0;
    for mesh in &body.meshes {
        groups
            .entry(&mesh.layer)
            .or_insert_with(Vec::new)
            .push(mesh);
        vertices += mesh.vertices.len();
        triangles += mesh.triangles.len();
        polygons += mesh.material_slots.len();
    }
    assert_eq!(
        (
            body.meshes.len(),
            groups.len(),
            vertices,
            polygons,
            triangles
        ),
        (2164, 25, 6730790, 11302331, 13408377)
    );
    let strands: usize = body.hair.iter().map(|g| g.anchors.len()).sum();
    let points: usize = body.hair.iter().map(|g| g.positions.len()).sum();
    assert_eq!((body.hair.len(), strands, points), (22, 204380, 1433542));
    let mut results = json!({});
    for (view, side) in [("front", false), ("side", true)] {
        let mut combined = vec![f32::INFINITY; WIDTH * HEIGHT];
        let mut buffer = combined.clone();
        for (name, meshes) in &groups {
            let digest = format!("{:x}", Sha256::digest(name.as_bytes()));
            let key = &digest[..16];
            let row = &reference["layers"][key];
            assert_eq!(row["inventory"]["meshes"], meshes.len());
            assert_eq!(
                row["inventory"]["triangles"],
                meshes.iter().map(|m| m.triangles.len()).sum::<usize>()
            );
            buffer.fill(f32::INFINITY);
            for mesh in meshes {
                draw_mesh(&mut buffer, mesh, side);
            }
            results[key][view] = measure(&buffer, &row[view]);
            for (z, &d) in combined.iter_mut().zip(&buffer) {
                *z = z.min(d);
            }
        }
        buffer.fill(f32::INFINITY);
        for group in &body.hair {
            for &position in &group.positions {
                let [x, y, d] = project(position, side);
                let i = y as usize * WIDTH + x as usize;
                buffer[i] = buffer[i].min(d as f32);
                combined[i] = combined[i].min(d as f32);
            }
        }
        results["groom"][view] = measure(&buffer, &reference["layers"]["groom"][view]);
        results["combined"][view] = measure(&combined, &reference["layers"]["combined"][view]);
    }
    let checks = results.as_object().unwrap();
    assert_eq!(checks.len(), 27);
    let passed = checks
        .values()
        .all(|row| ["front", "side"].iter().all(|v| row[*v]["pass"] == true));
    json!({"layers":results,"max_root_drift_mm":check_roots(body),"pass":passed})
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/assembly");
    let manifest = fs::read_to_string(base.join("manifest.json"))?;
    let body = load_reader(
        &manifest,
        BufReader::new(fs::File::open(base.join("data.bin"))?),
    )?;
    let report = compare(&body);
    println!("{}", serde_json::to_string_pretty(&report)?);
    if report["pass"] != true {
        return Err("depth comparison failed".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn asymmetric_projection() {
        assert_eq!(project([0.1, 1.6, 0.2], false), [612., 220., -200.]);
        assert_eq!(project([0.1, 1.6, 0.2], true), [312., 220., -100.]);
    }

    #[test]
    fn winding_and_depth() {
        let mut buffer = vec![f32::INFINITY; WIDTH * HEIGHT];
        let [a, b, c] = [[0., 0., 0.], [2., 0., 4.], [0., 2., 2.]];
        raster(&mut buffer, [a, c, b]);
        assert_eq!(buffer[0], 1.5);
        raster(&mut buffer, [a, b, c].map(|[x, y, _]| [x, y, -3.]));
        assert_eq!(buffer[0], -3.);
        assert!(!buffer[WIDTH + 1].is_finite());
    }

    #[test]
    fn reject_missing_coverage_and_wrong_depth() {
        let mut depth = vec![f32::INFINITY; WIDTH * HEIGHT];
        depth[0] = 1.;
        depth[1] = 3.;
        let mut baseline = json!({"occupied_px":2,"covered_occupied_px":0,"depth_mm":[1,2,3]});
        assert_eq!(measure(&depth, &baseline)["pass"], true);
        baseline["covered_occupied_px"] = json!(2);
        assert_eq!(measure(&depth, &baseline)["pass"], false);
        baseline["covered_occupied_px"] = json!(0);
        depth[1] = 3.3;
        assert_eq!(measure(&depth, &baseline)["pass"], false);
    }
}
