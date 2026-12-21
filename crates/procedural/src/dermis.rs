//! Generate the material attributes of the rest T09 mesh in vertex order.
//! The evaluated skin includes a fitted lid margin. The original material
//! basis predates that fit, so its coordinates cannot be recovered exactly.
use glam::{DMat3, DVec3, Vec2, Vec3};
use human_assembly::{Mesh, editable};

const COUNT: usize = 134_709;
const GUARD: usize = 8;
const LID: usize = 42;
const MARGINS: usize = 2 * LID;
const BASE: usize = COUNT - MARGINS;
type VascularSample = ([f32; 3], [f32; 2]);

fn millimetres([x, y, z]: [f32; 3]) -> Result<[f32; 3], String> {
    if ![x, y, z].iter().all(|v| v.abs() < 5.) {
        return Err("Invalid rest skin position".into());
    }
    Ok([x * 1000., -z * 1000., y * 1000.])
}

// The posterior lid rim was constructed at a fixed chord clearance from
// the globe. Use its anterior half to avoid the unconstrained corners.
// Solve |p-c|^2 = r^2 with the row mean subtracted to eliminate the radius.
fn eye_centre(rim: &[[f32; 3]]) -> Result<[f32; 3], String> {
    if rim.len() != LID {
        return Err("Incomplete lid contact".into());
    }
    let mut pts: [DVec3; LID] = std::array::from_fn(|i| Vec3::from(rim[i]).as_dvec3());
    pts.sort_unstable_by(|a, b| a.y.total_cmp(&b.y));
    let contact = &pts[..pts.len() / 2];
    let origin = contact.iter().copied().sum::<DVec3>() / contact.len() as f64;
    let mut gram = DMat3::ZERO;
    let mut rhs = DVec3::ZERO;
    for &point in contact {
        let v = point - origin;
        gram += DMat3::from_cols(v * v.x, v * v.y, v * v.z);
        rhs += v * v.length_squared();
    }
    if gram.determinant().abs() < 1e-8 {
        return Err("Degenerate skin lid contact".into());
    }
    Ok((origin + gram.inverse() * rhs * 0.5).as_vec3().to_array())
}

fn regions(p: Vec3) -> Vec2 {
    let ramp = |t: f32| {
        let t = t.clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    let arm =
        ramp((p.x.abs() - 155.) / 47.) * ramp((p.z - 510.) / 130.) * ramp((1480. - p.z) / 160.);
    Vec2::new(arm, (1. - arm) * ramp((p.z - 1430.) / 110.))
}

// PSN511 skin fit. Diffuse region membership over incident triangles
// so opposing limbs cannot exchange weights. The other two
// regions sum to 1-arm-head and do not enter the shader.
fn vascular(points: &[[f32; 3]], faces: &[[u32; 3]]) -> Result<Vec<VascularSample>, String> {
    let mut normals = vec![Vec3::ZERO; BASE];
    let mut degree = vec![0_f32; BASE];
    for &face in faces {
        let ids = face.map(|v| v as usize);
        if ids.iter().any(|&i| !(GUARD..BASE).contains(&i)) {
            return Err("Invalid skin face".into());
        }
        let [a, b, c] = ids.map(|i| Vec3::from(points[i]));
        if a.z >= 1485. && b.z >= 1485. && c.z >= 1485. {
            for i in ids {
                degree[i] += 1.;
            }
            continue;
        }
        let n = (b - a).cross(c - a).normalize_or_zero();
        let edges = [b - a, c - b, a - c].map(Vec3::normalize_or_zero);
        for (k, i) in ids.into_iter().enumerate() {
            let angle = (-edges[(k + 2) % 3]).angle_between(edges[k]);
            normals[i] += n * angle;
            degree[i] += 1.;
        }
    }
    let mut weights: Vec<_> = points
        .iter()
        .take(BASE)
        .map(|&p| regions(p.into()))
        .collect();
    let mut sum = vec![Vec2::ZERO; BASE];
    for _ in 0..24 {
        sum.fill(Vec2::ZERO);
        for &face in faces {
            let [a, b, c] = face.map(|v| v as usize);
            sum[a] += weights[c];
            sum[b] += weights[a];
            sum[c] += weights[b];
        }
        for i in GUARD..BASE {
            if degree[i] > 0. {
                weights[i] = weights[i] * 0.52 + sum[i] * (0.48 / degree[i]);
            }
        }
    }
    let mut result = Vec::with_capacity(COUNT);
    for i in 0..BASE {
        let p = Vec3::from(points[i]);
        // The torso and limbs retained the original inward 1.4 mm shell.
        // Above the neck seam the source transferred old weights onto a
        // remeshed head. Only its current surface is available here.
        let sample = if p.z < 1485. {
            p - normals[i].normalize_or_zero() * 1.4
        } else {
            p
        };
        result.push((
            sample.to_array(),
            weights[i].clamp(Vec2::ZERO, Vec2::ONE).to_array(),
        ));
    }
    result.extend_from_within(BASE - MARGINS..);
    Ok(result)
}

/// Evaluate the 11 little-endian f32 values per point at rest. Reuse the
/// resulting material as the skin moves. Regeneration on a deformed body
/// would make the grain slide over the skin.
pub fn generate(skin: &Mesh) -> Result<Vec<u8>, String> {
    if !skin.layer.starts_with("T09 ")
        || skin.vertices.len() != COUNT
        || skin.triangles.len() != 268_845
    {
        return Err("Expected the rest T09 skin".into());
    }
    let mut points: Vec<_> = skin
        .vertices
        .iter()
        .copied()
        .map(millimetres)
        .collect::<Result<_, _>>()?;
    points[..GUARD].fill([0.; 3]);
    let centres = [
        eye_centre(&points[BASE..BASE + LID])?,
        eye_centre(&points[BASE + LID..])?,
    ];
    // Omit the fitting box and the two rows of lid extrusion triangles.
    let faces = &skin.triangles[12..skin.triangles.len() - 2 * MARGINS];
    let controls = editable::predict_skin_drivers(&points, centres, &vascular(&points, faces)?)?;
    let mut result = Vec::with_capacity(COUNT * 44);
    for (&p, attr) in points.iter().take(BASE).zip(controls) {
        result.extend_from_slice(attr.map(f32::to_le_bytes).as_flattened());
        result.extend_from_slice(p.map(f32::to_le_bytes).as_flattened());
        result.extend_from_slice(
            editable::skin_texture(p)
                .map(f32::to_le_bytes)
                .as_flattened(),
        );
    }
    // The posterior 2 mm extrusion inherits the outer margin attributes.
    result.extend_from_within((BASE - MARGINS) * 44..);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn axes_units_and_invalid_points() {
        assert_eq!(
            millimetres([0.25, 1.5, 0.125]).unwrap(),
            [250., -125., 1500.]
        );
        for x in [f32::NAN, f32::INFINITY, -5.] {
            assert!(millimetres([x, 0., 0.]).is_err());
        }
    }

    #[test]
    fn sphere_fit_recovers_centre_and_rejects_a_flat_margin() {
        let centre = Vec3::new(27., -93., 1594.);
        let mut rim = [[0.; 3]; LID];
        for (i, point) in rim.iter_mut().enumerate() {
            let theta = std::f32::consts::TAU * i as f32 / LID as f32;
            let x = 10. * theta.cos();
            let z = 4. * theta.sin();
            let y = -(144. - x * x - z * z).sqrt();
            *point = (centre + Vec3::new(x, y, z)).to_array();
        }
        assert!(Vec3::from(eye_centre(&rim).unwrap()).distance(centre) < 0.001);
        assert!(eye_centre(&rim[..LID - 1]).is_err());
        assert!(eye_centre(&[[0.; 3]; LID]).is_err());
    }

    #[test]
    fn vascular_regions_follow_the_source_ramps() {
        assert_eq!(regions(Vec3::new(0., 0., 1200.)), Vec2::ZERO);
        assert_eq!(regions(Vec3::new(-245., 0., 720.)), Vec2::X);
        assert_eq!(regions(Vec3::new(0., 0., 1600.)), Vec2::Y);
        assert!(vascular(&[], &[[0, 1, u32::MAX]]).is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires private assembly and Blender skin capture"]
    fn compare_rest_fields() {
        let body = crate::reference();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/skin");
        let reference = std::sync::Arc::new(std::fs::read(root.join("attributes.bin")).unwrap());
        let cache = human_skin::PaletteCache::default();
        let old = cache.get(&reference).unwrap();
        let start = std::time::Instant::now();
        let result = generate(&body.meshes[1652]).unwrap();
        println!("Generated {COUNT} skin rows in {:?}", start.elapsed());
        assert_eq!(result.len(), COUNT * 44);
        assert_eq!(result.len(), reference.len());
        assert_eq!(&result[..GUARD * 44], &reference[..GUARD * 44]);
        assert_eq!(
            &result[BASE * 44..],
            &result[(BASE - MARGINS) * 44..BASE * 44]
        );
        let new = human_skin::generated_palette(&result).unwrap();
        let mut sum = [0.; 11];
        let mut peak = [0_f32; 11];
        let mut distances = Vec::with_capacity(COUNT);
        let mut errors = [0_u64; 4];
        let mut maxima = [0_u8; 4];
        let mut matches = 0;
        let mut changed_far_from_fit = 0;
        let mut large_displacements = 0;
        for (a, b) in reference.chunks_exact(44).zip(result.chunks_exact(44)) {
            let mut xyz2 = 0.;
            for k in 0..11 {
                let read = |row: &[u8]| f32::from_le_bytes(row.as_chunks::<4>().0[k]);
                let d = (read(a) - read(b)).abs();
                assert!(d.is_finite());
                sum[k] += f64::from(d);
                peak[k] = peak[k].max(d);
                if (3..6).contains(&k) {
                    xyz2 += d * d;
                }
            }
            distances.push(xyz2.sqrt());
        }
        for (i, (&(a, r), &(b, s))) in old.iter().zip(&new).enumerate() {
            assert_eq!(a[3], b[3]);
            matches += usize::from((a, r) == (b, s));
            large_displacements += usize::from(distances[i] > 0.01);
            changed_far_from_fit += usize::from(distances[i] <= 0.01 && (a, r) != (b, s));
            for (k, d) in [
                a[0].abs_diff(b[0]),
                a[1].abs_diff(b[1]),
                a[2].abs_diff(b[2]),
                r.abs_diff(s),
            ]
            .into_iter()
            .enumerate()
            {
                errors[k] += u64::from(d);
                maxima[k] = maxima[k].max(d);
            }
        }
        distances.sort_unstable_by(f32::total_cmp);
        println!(
            "XYZ distance mm mean/p95/max {:?}",
            [
                distances.iter().sum::<f32>() / COUNT as f32,
                distances[COUNT * 95 / 100],
                distances[COUNT - 1]
            ]
        );
        println!(
            "Response, lag, orbital, XYZ mm and five texture fields MAE {:?} peak {peak:?}",
            sum.map(|x| x / COUNT as f64)
        );
        println!(
            "RGB and roughness bytes MAE {:?} peak {maxima:?}, {matches} exact rows",
            errors.map(|x| x as f64 / COUNT as f64)
        );
        println!(
            "{large_displacements} coordinates differ by over 0.01 mm, {changed_far_from_fit} packed rows changed below that distance"
        );
        // Regression bounds on numeric fields. Visual approval is separate.
        assert!(distances[COUNT * 95 / 100] < 0.001);
        assert!(peak[0] < 0.03 && peak[1] < 0.005 && peak[2] < 0.003);
        assert!(matches > COUNT * 97 / 100);
        assert!(errors.iter().all(|&x| x as f64 / (COUNT as f64) < 0.21));
    }
}
