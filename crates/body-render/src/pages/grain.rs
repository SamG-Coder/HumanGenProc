//! Texture frames for the fixed rest surfaces. The scene authored Rest grain
//! in millimetres before smoothing and contact corrections. The native baker
//! recovers its directions once from the unsplit control mesh.
use glam::DVec3;
use human_assembly::{Assembly, Mesh, editable::tissue_grain};

type Frame = [[f32; 4]; 4];

const WORLD: Frame = [
    [1., 0., 0., 0.],
    [0., 1., 0., 0.],
    [0., 0., 1., 0.],
    [0.; 4],
];

fn mm([x, y, z]: [f32; 3]) -> DVec3 {
    DVec3::new(x.into(), -f64::from(z), y.into()) * 1000.
}

fn frame(axes: [DVec3; 3], origin: DVec3, kind: f32) -> Frame {
    let [u, v, w] = axes.map(|axis| axis.extend(-axis.dot(origin)).as_vec4().to_array());
    [u, v, w, [kind, 0., 0., 0.]]
}

// Symmetric 3x3 Jacobi rotations. No trigonometry or dependency on the
// orientation, precision or ordering chosen by a platform BLAS library.
fn principal_axes(points: &[DVec3], centre: DVec3) -> [DVec3; 3] {
    let mut rows = [DVec3::ZERO; 3];
    for &p in points {
        let q = p - centre;
        for i in 0..3 {
            rows[i] += q * q[i];
        }
    }
    let mut axes = [DVec3::X, DVec3::Y, DVec3::Z];
    for _ in 0..12 {
        let mut changed = false;
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let off = rows[i][j];
            if off.abs() <= f64::EPSILON * (rows[i][i].abs() + rows[j][j].abs()) {
                continue;
            }
            changed = true;
            let tau = (rows[j][j] - rows[i][i]) / (2. * off);
            let t = tau.signum() / (tau.abs() + (1. + tau * tau).sqrt());
            let c = (1. + t * t).sqrt().recip();
            let s = c * t;
            let (u, v) = (axes[i], axes[j]);
            axes[i] = c * u - s * v;
            axes[j] = s * u + c * v;
            rows[i][i] -= t * off;
            rows[j][j] += t * off;
            rows[i][j] = 0.;
            rows[j][i] = 0.;
            let k = 3 - i - j;
            let (a, b) = (rows[i][k], rows[j][k]);
            rows[i][k] = c * a - s * b;
            rows[j][k] = s * a + c * b;
            rows[k][i] = rows[i][k];
            rows[k][j] = rows[j][k];
        }
        if !changed {
            break;
        }
    }
    let mut order = [0, 1, 2];
    order.sort_by(|&a, &b| rows[a][a].total_cmp(&rows[b][b]));
    order.map(|i| axes[i])
}

fn axis_signs(code: u8) -> DVec3 {
    DVec3::from_array(std::array::from_fn(|i| {
        if code & (1 << i) == 0 { 1. } else { -1. }
    }))
}

// The eigenvectors are unoriented. Select just their three signs using a
// deterministic set of reference colours. The fine strand term multiplies
// all channels, so project out its gain before comparing the colour ramps.
fn orient(points: &[DVec3], origin: DVec3, axes: [DVec3; 3], rgb: &[u8], muscle: bool) -> u8 {
    let (lo, hi) = if muscle {
        (
            DVec3::new(0.130136475, 0.008568126, 0.01850022),
            DVec3::new(0.54572445, 0.08021982, 0.052860647),
        )
    } else {
        (
            DVec3::new(0.40724021, 0.25015828, 0.18447499),
            DVec3::new(0.92158186, 0.81484658, 0.61049557),
        )
    };
    let mut errors = [0.; 8];
    let count = points.len().min(48);
    for n in 0..count {
        let i = (n * points.len()) / count;
        let q = DVec3::from_array(axes.map(|axis| axis.dot(points[i] - origin)));
        let target = DVec3::from_array(std::array::from_fn(|j| f64::from(rgb[3 * i + j]) / 255.));
        for (k, error) in errors.iter_mut().enumerate() {
            let value = tissue_grain((q * axis_signs(k as u8)).as_vec3().to_array());
            let colour = lo.lerp(hi, ((value as f64 - 0.15) / 0.70).clamp(0., 1.));
            let gain = (target.dot(colour) / colour.length_squared()).clamp(0.73, 1.);
            *error += (colour * gain - target).length_squared();
        }
    }
    (0..8)
        .min_by(|&a, &b| errors[a].total_cmp(&errors[b]))
        .unwrap() as u8
}

// The broad fan muscles converge on the mean of the most distal six
// percent of vertices. The shader applies atan2 and the original depth
// floor after the linear projection into this local frame.
fn fan(points: &[DVec3], centre: DVec3, pectoral: bool) -> Result<Frame, String> {
    let distance = |p: &DVec3| if pectoral { p.x.abs() } else { -p.z };
    let mut d: Vec<_> = points.iter().map(distance).collect();
    let index = (94 * (points.len() - 1)).div_ceil(100);
    let threshold = *d.select_nth_unstable_by(index, f64::total_cmp).1;
    let selected = points.iter().filter(|&p| distance(p) >= threshold);
    let tip = selected.clone().copied().sum::<DVec3>() / selected.count() as f64;
    let v = (tip - centre)
        .try_normalize()
        .ok_or("Missing muscle fan direction")?;
    let e = v
        .cross(DVec3::Y)
        .try_normalize()
        .ok_or("Degenerate muscle fan")?;
    Ok(frame([e, e.cross(v), v], tip + v * 32., 2.))
}

enum Orientation<'a> {
    Samples(&'a [u8]),
    Signs(u8),
}

fn for_mesh(mesh: &Mesh, orientation: Orientation<'_>) -> Result<(Frame, u8), String> {
    let unambiguous = |frame| {
        if matches!(orientation, Orientation::Signs(1..)) {
            return Err(format!("Unexpected grain signs on {}", mesh.name));
        }
        Ok((frame, 0))
    };
    let muscle_layer = mesh.layer.starts_with("T04 ");
    if !muscle_layer && !mesh.layer.starts_with("T03 ") {
        return unambiguous(WORLD);
    }
    let name = mesh.name.to_ascii_lowercase();
    // The neck remeshes kept Cartesian coordinates. The small draped tarsal
    // plates approximate the original grain using these coordinates.
    // The rectus insertion ramp uses a scalar attachment field instead.
    let slot = mesh.materials.first().and_then(Option::as_deref);
    if name.starts_with("sternocleidomastoid muscle.")
        || name.contains(" tarsus.")
        || slot.is_some_and(|s| s.starts_with("Tissue   |   Muscle."))
    {
        return unambiguous(WORLD);
    }
    let points: Vec<_> = mesh.vertices.iter().copied().map(mm).collect();
    if points.len() < 3 || points.iter().any(|p| !p.is_finite()) {
        return Err("Invalid grain control surface".into());
    }
    let centre = points.iter().copied().sum::<DVec3>() / points.len() as f64;
    let polished = muscle_layer && points.len() >= 180;
    if polished
        && [
            "pectoralis major",
            "deltoid muscle",
            "gluteus maximus",
            "gluteus medius",
            "temporalis muscle",
        ]
        .iter()
        .any(|part| name.contains(part))
    {
        return unambiguous(fan(&points, centre, name.contains("pectoralis"))?);
    }
    let mut axes = principal_axes(&points, centre);
    axes[2] *= if polished { 0.033 } else { 0.057 };
    let origin = if polished { centre } else { DVec3::ZERO };
    let muscle = match slot {
        Some("Tissue   |   Cord") => false,
        Some("Tissue   |   Muscle") => true,
        _ => return Err(format!("Unexpected material on {}", mesh.name)),
    };
    let code = match orientation {
        Orientation::Samples(rgb) => orient(&points, origin, axes, rgb, muscle),
        Orientation::Signs(code @ 0..=7) => code,
        Orientation::Signs(_) => return Err(format!("Invalid grain signs on {}", mesh.name)),
    };
    let signs = axis_signs(code);
    let axes = std::array::from_fn(|i| axes[i] * signs[i]);
    Ok((frame(axes, origin, 1.), code))
}

fn controls(body: &Assembly) -> Result<&[Mesh], String> {
    if body.state_key().is_some() || body.meshes.len() != 2164 {
        return Err("Expected the pinned rest surfaces".into());
    }
    if body.meshes.iter().any(|mesh| {
        mesh.original_vertices != mesh.vertices.len()
            || mesh.original_vertices == 0
            || mesh.original_triangles != mesh.triangles.len()
            || mesh.original_slots != mesh.materials.len()
            || mesh.original_slots == 0
            || !mesh.normals.is_empty()
    }) {
        return Err("Build grain frames before subdivision".into());
    }
    Ok(&body.meshes)
}

/// The shader multiplies rows 0..3 by (Blender millimetres, 1).
/// Row 3.x selects world, principal-axis or fan reconstruction.
pub(super) fn calibrate(body: &Assembly) -> Result<(Vec<Frame>, Vec<u8>), String> {
    let meshes = controls(body)?;
    let mut field = body
        .tissue_attributes
        .as_deref()
        .ok_or("Missing tissue orientation samples")?;
    let mut frames = Vec::with_capacity(meshes.len());
    let mut signs = Vec::with_capacity(meshes.len());
    for mesh in meshes {
        let len = mesh
            .original_vertices
            .checked_mul(mesh.original_slots)
            .and_then(|n| n.checked_mul(3))
            .ok_or("Oversized tissue samples")?;
        let colours = field.split_off(..len).ok_or("Truncated tissue samples")?;
        let (frame, code) = for_mesh(mesh, Orientation::Samples(colours))?;
        frames.push(frame);
        signs.push(code);
    }
    if !field.is_empty() {
        return Err("Trailing tissue samples".into());
    }
    Ok((frames, signs))
}

pub(super) fn restore(body: &Assembly, signs: &[u8]) -> Result<Vec<Frame>, String> {
    let meshes = controls(body)?;
    if signs.len() != meshes.len() {
        return Err("Incorrect grain sign count".into());
    }
    meshes
        .iter()
        .zip(signs)
        .map(|(mesh, &code)| for_mesh(mesh, Orientation::Signs(code)).map(|(frame, _)| frame))
        .collect()
}

// The colour at an insertion depends on the fraction of incident control
// triangles assigned Cord, smoothed twice over the original undirected
// edges. Tessellation diagonals would bias both this count and the blur.
fn on_cage(n: usize, triangles: &[([usize; 3], bool)]) -> Result<Vec<f32>, String> {
    let mut value = vec![0.; n];
    let mut total = vec![0usize; n];
    let mut edges = Vec::with_capacity(3 * triangles.len());
    for &(ids, cord) in triangles {
        for i in 0..3 {
            let a = ids[i];
            let b = ids[(i + 1) % 3];
            if a >= n || b >= n || a == b {
                return Err("Invalid insertion cage edge".into());
            }
            edges.push((a.min(b), a.max(b)));
            total[a] += 1;
            if cord {
                value[a] += 1.;
            }
        }
    }
    for (v, &count) in value.iter_mut().zip(&total) {
        if count == 0 {
            return Err("Isolated insertion vertex".into());
        }
        *v /= count as f64;
    }
    edges.sort_unstable();
    edges.dedup();
    total.fill(0);
    for &(a, b) in &edges {
        total[a] += 1;
        total[b] += 1;
    }
    for _ in 0..2 {
        let mut sum = vec![0.; n];
        for &(a, b) in &edges {
            sum[a] += value[b];
            sum[b] += value[a];
        }
        for i in 0..n {
            value[i] = (value[i] + sum[i] / total[i] as f64) * 0.5;
        }
    }
    Ok(value.into_iter().map(|v| v as f32).collect())
}

/// Restore the scalar junction field on both the cage and its linear
/// attribute subdivision. Geometry uses a separate Catmull-Clark stencil.
pub(super) fn insertion(mesh: &Mesh) -> Result<Vec<u16>, String> {
    let cord = mesh
        .materials
        .iter()
        .position(|m| {
            m.as_deref()
                .is_some_and(|n| n.starts_with("Tissue   |   Cord."))
        })
        .ok_or("Missing insertion material")? as u32;
    let n = mesh.original_vertices;
    let refined = n != mesh.vertices.len();
    let stride = if refined { 6 } else { 1 };
    if n == 0
        || n > mesh.vertices.len()
        || mesh.triangles.len() != stride * mesh.original_triangles
        || mesh.triangles.len() != mesh.polygon_indices.len()
    {
        return Err("Invalid insertion mesh dimensions".into());
    }
    let mut triangles = Vec::with_capacity(mesh.original_triangles);
    for (group, polys) in mesh
        .triangles
        .chunks_exact(stride)
        .zip(mesh.polygon_indices.chunks_exact(stride))
    {
        let ids = if refined {
            [group[0][0], group[2][0], group[4][0]]
        } else {
            group[0]
        };
        let slot = mesh
            .material_slots
            .get(polys[0] as usize)
            .ok_or("Missing parent material")?;
        if polys
            .iter()
            .any(|&p| mesh.material_slots.get(p as usize) != Some(slot))
        {
            return Err("Split insertion face".into());
        }
        triangles.push((ids.map(|i| i as usize), *slot == cord));
    }
    let mut values = on_cage(n, &triangles)?;
    if refined {
        values.resize(mesh.vertices.len(), f32::NAN);
        // Three quads per control triangle. For either Blender diagonal,
        // the first triangle starts at the corner and the outgoing edge.
        // The second triangle has the face centre as its middle vertex.
        for (group, &(corners, _)) in mesh.triangles.chunks_exact(6).zip(&triangles) {
            let v = corners.map(|i| values[i]);
            let centre = group[1][1] as usize;
            for k in 0..3 {
                let edge = group[2 * k][1] as usize;
                if edge < n
                    || centre < n
                    || edge >= values.len()
                    || centre >= values.len()
                    || group[2 * k + 1][1] as usize != centre
                    || group[(2 * k + 3) % 6][2] as usize != edge
                {
                    return Err("Invalid insertion subdivision".into());
                }
                values[edge] = (v[k] + v[(k + 1) % 3]) * 0.5;
            }
            values[centre] = v.into_iter().map(|x| x * (1. / 3.)).sum();
        }
    }
    if !values.iter().all(|v| (0.0..=1.0).contains(v)) {
        return Err("Incomplete insertion mask".into());
    }
    Ok(values
        .into_iter()
        .map(|v| (f64::from(v) * 65535.).round() as u16)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orientation_bits_flip_only_the_selected_principal_axes() {
        let mut mesh = Mesh {
            name: "example".into(),
            layer: "T04   Muscles".into(),
            original_vertices: 4,
            original_slots: 1,
            original_triangles: 0,
            vertices: vec![[0.; 3], [0.01, 0., 0.], [0., 0.02, 0.], [0., 0., 0.03]],
            normals: vec![],
            triangles: vec![],
            polygon_indices: vec![],
            material_slots: vec![],
            materials: vec![Some("Tissue   |   Muscle".into())],
        };
        let (baseline, _) = for_mesh(&mesh, Orientation::Signs(0)).unwrap();
        assert_eq!(baseline[3][0], 1.);
        for code in 0..8 {
            let (rows, stored) = for_mesh(&mesh, Orientation::Signs(code)).unwrap();
            assert_eq!(stored, code);
            for i in 0..3 {
                let sign = if code & (1 << i) == 0 { 1. } else { -1. };
                assert_eq!(rows[i], baseline[i].map(|v| v * sign));
            }
        }
        assert!(for_mesh(&mesh, Orientation::Signs(8)).is_err());
        mesh.layer = "T08   Viscera".into();
        assert_eq!(for_mesh(&mesh, Orientation::Signs(0)).unwrap(), (WORLD, 0));
        assert!(for_mesh(&mesh, Orientation::Signs(1)).is_err());
    }

    #[test]
    fn principal_axes_follow_variance_and_not_the_world_origin() {
        let origin = DVec3::new(30., -20., 1500.);
        let u = DVec3::new(1., 2., -1.).normalize();
        let v = u.cross(DVec3::Y).normalize();
        let expected = [u, v, u.cross(v)];
        let mut cloud = Vec::new();
        for (k, &axis) in expected.iter().enumerate() {
            let length = 2_f64.powi(k as i32);
            cloud.extend([origin + length * axis, origin - length * axis]);
        }
        for (actual, target) in principal_axes(&cloud, origin).iter().zip(expected) {
            assert!((actual.dot(target).abs() - 1.).abs() < 1e-12);
        }
    }

    #[test]
    fn fan_converges_towards_the_distal_pec_tip() {
        let points = [
            DVec3::new(-8., 0., 2.),
            DVec3::new(-2., 0., 1.),
            DVec3::ZERO,
        ];
        let rows = fan(&points, points.iter().copied().sum::<DVec3>() / 3., true).unwrap();
        assert_eq!(rows[3][0], 2.);
        let q = rows.map(|r| {
            DVec3::from_array([r[0] as f64, r[1] as f64, r[2] as f64]).dot(points[0]) + r[3] as f64
        });
        assert!(q[0].abs() < 1e-5 && q[1].abs() < 1e-5 && (q[2] + 32.).abs() < 1e-5);
        assert!(fan(&[DVec3::ZERO; 3], DVec3::ZERO, true).is_err());
    }

    #[test]
    fn junction_diffuses_on_the_original_cage() {
        let mixed = [([0, 1, 2], true), ([1, 0, 3], false)];
        assert_eq!(on_cage(4, &mixed).unwrap(), [0.5, 0.5, 0.625, 0.375]);
        assert!(on_cage(3, &mixed).is_err());
        assert!(on_cage(5, &mixed).is_err());
    }

    #[test]
    fn alternate_diagonal_keeps_linear_insertion_weights() {
        let mut mesh = Mesh {
            name: "insertion".into(),
            layer: "T04".into(),
            original_vertices: 4,
            original_slots: 2,
            original_triangles: 2,
            vertices: vec![[0.; 3]; 11],
            normals: Vec::new(),
            triangles: vec![
                [0, 4, 6],
                [4, 9, 6],
                [1, 5, 9],
                [1, 9, 4],
                [2, 6, 9],
                [2, 9, 5],
                [1, 4, 10],
                [1, 10, 8],
                [0, 7, 10],
                [0, 10, 4],
                [3, 8, 10],
                [3, 10, 7],
            ],
            polygon_indices: vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5],
            material_slots: vec![1, 1, 1, 0, 0, 0],
            materials: vec![
                Some("Tissue   |   Muscle.001".into()),
                Some("Tissue   |   Cord.001".into()),
            ],
        };
        let mask = insertion(&mesh).unwrap();
        assert_eq!(mask[4], 32_768);
        assert_eq!(mask[5], 36_863);
        assert_eq!(mask[9], 35_498);
        mesh.triangles[3][2] = 8;
        assert!(insertion(&mesh).is_err());
    }
}
