//! Sternum from the PSN 511 study (model/sternum.py). All distances through
//! the fairing and rim passes are millimetres. The section dimensions and
//! relief describe the authored anatomical estimate.

use crate::Surface;
use glam::Vec3;
use std::f64::consts::TAU;

const N: usize = 112;
const ROWS: usize = 377;

// Superior height, half breadth at the margins, half AP thickness.
const SECTIONS: &[[f64; 3]] = &[
    [1245., 0.9, 0.65],
    [1246., 2.5, 1.3],
    [1250., 4.0, 1.7],
    [1257., 5.3, 2.0],
    [1263., 5.8, 2.4],
    [1266., 7.4, 2.8],
    [1268., 10.0, 4.0],
    [1271., 9.5, 4.3],
    [1276., 14.5, 5.3],
    [1278., 15.8, 5.6],
    [1283., 14.3, 5.4],
    [1289., 17.8, 5.2],
    [1291., 17.7, 5.4],
    [1297., 15.9, 5.2],
    [1304., 17.5, 4.7],
    [1311., 16.6, 4.7],
    [1319., 13.9, 5.4],
    [1326., 15.5, 5.1],
    [1330., 15.4, 4.7],
    [1337., 14.1, 4.7],
    [1344., 12.2, 5.0],
    [1351., 13.9, 5.2],
    [1359., 14.1, 4.8],
    [1366., 15.5, 5.8],
    [1372., 13.9, 6.3],
    [1374., 13.8, 6.2],
    [1379., 16.3, 6.0],
    [1386., 19.9, 5.8],
    [1392., 25.9, 6.5],
    [1394., 26.6, 7.1],
    [1399., 25.7, 7.4],
    [1404., 26.4, 7.3],
    [1406., 25.2, 7.2],
    [1409., 20.7, 7.7],
    [1413., 17.6, 7.6],
    [1416., 16.5, 7.6],
    [1422., 15.6, 6.3],
    [1426., 14.6, 5.6],
    [1428., 13.8, 4.6],
    [1430., 12.8, 3.6],
];

// AP centreline along the inclined plate.
const MID: &[[f64; 2]] = &[
    [1245., -105.7],
    [1257., -104.1],
    [1268., -105.0],
    [1285., -105.0],
    [1319., -100.7],
    [1344., -95.1],
    [1373., -88.6],
    [1395., -81.4],
    [1430., -72.7],
];

// Costal beds from first to seventh (height, half span, depth).
const BEDS: [[f64; 3]; 7] = [
    [1399., 6., 1.45],
    [1373., 5.6, 1.05],
    [1344., 6.6, 1.43],
    [1319., 5.9, 1.22],
    [1297., 5.3, 1.27],
    [1283., 4.6, 1.12],
    [1271., 3.7, 1.1],
];

// The source uses an unweighted harmonic mean of secants at interior
// knots, with horizontal tangents at extrema.
fn profile<const K: usize>(keys: &[[f64; K]], col: usize, z: f64) -> f64 {
    let secant = |i: usize| (keys[i + 1][col] - keys[i][col]) / (keys[i + 1][0] - keys[i][0]);
    let slope = |i| {
        if i == 0 {
            return secant(0);
        }
        if i + 1 == keys.len() {
            return secant(i - 1);
        }
        let (l, r) = (secant(i - 1), secant(i));
        if l * r > 0. { 2. * l * r / (l + r) } else { 0. }
    };
    let i = keys.partition_point(|k| k[0] < z).clamp(1, keys.len() - 1) - 1;
    let d = keys[i + 1][0] - keys[i][0];
    let t = (z - keys[i][0]) / d;
    let q = 1. - t;
    keys[i][col] * (1. + 2. * t) * q * q
        + keys[i + 1][col] * (3. - 2. * t) * t * t
        + d * (slope(i) * t * q * q - slope(i + 1) * t * t * q)
}

fn g(x: f64, r: f64) -> f64 {
    (-(x / r).powi(2)).exp()
}

fn s(x: f64) -> f64 {
    let b = x.clamp(0., 1.);
    b * b * (3. - 2. * b)
}

fn height(row: usize) -> f64 {
    1245. + row as f64 * (185. / (ROWS - 1) as f64)
}

// x and y follow the superellipse before local sculpting. u and v
// retain those original coordinates normalised by the half extents.
fn sculpt(z: f64, w: f64, t: f64, center: f64, u: f64, v: f64) -> [f64; 3] {
    let mut x = w * u;
    let mut y = center + t * v;
    let a = u.abs();
    let side = u.signum();
    let front = (-v).max(0.);
    let back = v.max(0.);
    let a2 = a * a;

    // Jugular notch and oblique upper border. Opposite costal beds sit
    // at slightly different heights.
    let mut h =
        z - 6.25 * (1. - a2).powf(1.65) * g(z - 1430., 12.) - 1.75 * a.powi(8) * g(z - 1430., 3.9);
    h += 0.64 * u * g(z - 1428., 10.) - 0.38 * v * g(z - 1428., 7.);
    h += 0.74 * u * ((z - 1290.) * 0.085).sin() * s((1410. - z) / 25.) * s((z - 1250.) / 20.);
    x += 0.52 * ((z - 1300.) / 29.).sin() + 1.4 * g(z - 1254., 6.);

    // Posterior concavity, clavicular beds and anterior manubrial ridges.
    y += a2 * (w / 17.).powf(1.45) * 1.18 + 1.75 * g(z - 1392., 13.) - 1.14 * g(z - 1374., 7.);
    y += 0.16 * u * ((z - 1300.) * 0.16).sin();
    let sc = ((z - 1416.4 + 0.9 * v) / 10.).powi(2) + ((v - 0.09) / 0.8).powi(2);
    x -= side
        * a.powi(6)
        * (1.21 * (-1.6 * sc).exp() - 0.51 * g(sc - 1., 0.36) + 0.5 * v * g(z - 1417., 11.));
    x += u * 0.58 * g(z - 1424., 3.);
    let mut relief = 1.08 * g(a - 0.59 - 0.10 * ((z - 1392.) / 8.).sin(), 0.16) * g(z - 1404., 18.);
    relief += 0.86 * g(a - 0.61, 0.23) * g(z - 1418., 6.) - 0.62 * g(a, 0.42) * g(z - 1408., 12.);
    relief += 0.55 * g(z - 1420. - 5. * a2, 1.8);

    let d = z - 1373.35 + 0.67 * (x * 0.31).sin() + 0.22 * (x * 0.87).cos();
    let seam = 1.45 * g(d - 2.35, 2.3) + 0.83 * g(d + 2., 1.7) - 1.03 * g(d, 0.85);
    relief += seam;
    x -= u.powi(5) * 0.72 * g(d, 1.2);

    // Each bed cuts the margin in sequence. Use the displaced x for
    // the three fusion lines, as in the study.
    let mut rims = 0.;
    for (i, [zp, half, cut]) in BEDS.into_iter().enumerate() {
        let delta = z - zp + 0.65 * v + 0.28 * u;
        let rad = (delta / half).powi(2) + ((v - 0.04) / 0.78).powi(2);
        x -= side * a.powi(8) * (cut * (-rad * 1.7).exp() - 0.66 * g(rad - 0.94, 0.37));
        rims += 1.08 * g(a - 0.84, 0.11) * g(delta, half * 0.92);
        if (2..=4).contains(&i) {
            let p =
                delta - 1.4 * (1. - a2) + 0.6 * (u * 5. + i as f64).sin() + 0.28 * (x * 0.92).sin();
            relief +=
                (1.02 + 0.25 * (0.47 * x + i as f64).cos()) * g(p, 1.65) - 0.23 * g(p + 2.15, 1.3);
            y += back * 0.29 * g(p, 2.);
        }
    }
    relief += rims + 0.58 * g(a - 0.71 - 0.065 * (0.2 * z).sin(), 0.13) * g(z - 1326., 48.);
    relief -= 0.48 * g(z - 1304., 5.2) * g(x - 1., 5.1);
    relief -= 0.89 * g(z - 1267.5 - 0.08 * x, 1.1);
    relief += 0.65 * g(z - 1264., 4.5) * g(x - 0.3, 2.9);
    y -= front * relief;
    y += back * (0.68 * seam + 0.47 * rims + 0.74 * g(a - 0.74, 0.18) * g(z - 1297., 24.));
    y += 0.83 * g(z - 1260., 7.) - 1.12 * g(z - 1249., 4.);

    // Vary the texture at insertion sites. Keep the inner plate smooth.
    let broad = 0.18 * (0.46 * x + 0.20 * h).sin() * (0.37 * h - 0.1 * x).cos()
        + 0.12 * (0.42 * h + 0.31 * x).sin() * (0.78 * x - 0.18 * h).sin();
    let rough = 0.076 * (0.94 * x + 0.76 * h).sin() * (0.63 * h - 0.91 * x).sin()
        + 0.061 * (1.87 * x + 0.73 * h).sin() * (0.52 * x - 1.52 * h).cos();
    y += v
        * ((1. - 0.58 * back) * broad
            + rough * (0.6 + rims + g(a - 0.67, 0.21) + 0.74 * g(h - 1373., 4.)))
        * s((z - 1246.) / 8.);
    x +=
        u.powi(5) * 0.15 * (h * 1.01 + v).sin() * (2.6 * v + h * 0.55).cos() * s((z - 1252.) / 12.);
    let central = g(a, 0.75) * g(z - 1398., 14.);
    y += central * (0.59 * g(z - 1394., 2.8) + 0.88 * g(z - 1405., 3.1) - 0.47 * g(z - 1399., 4.8));
    y -= 0.49 * g(a - 0.48, 0.14) * g(z - 1405. - 7. * a, 9.) * front;
    x += a.powi(6) * (0.48 * (0.22 * h).sin() + 0.28 * (0.45 * h).cos()) * g(h - 1335., 62.);
    x += 0.55 * u * g(h - 1324., 14.);
    y -= 0.24 * back * (0.13 * z).sin() * g(a, 0.75);
    [x, y, h]
}

// Fair the anterior fossa along the original meridians. Read from
// the unfiltered plate for the full pass to keep the filter symmetric.
fn plate() -> Vec<Vec3> {
    let ring: [[f64; 2]; N] = std::array::from_fn(|j| {
        let (x, y) = (j as f64 * TAU / N as f64).sin_cos();
        let radius = (x.abs().powf(3.05) + y.abs().powf(3.05)).powf(-1. / 3.05);
        [x * radius, -y * radius]
    });
    let mut points = Vec::with_capacity(ROWS * N);
    for row in 0..ROWS {
        let z = height(row);
        let w = profile(SECTIONS, 1, z);
        let t = profile(SECTIONS, 2, z);
        let center = profile(MID, 1, z);
        points.extend(ring.iter().map(|&[u, v]| sculpt(z, w, t, center, u, v)));
    }
    let kernel: [f64; 43] = std::array::from_fn(|j| (-0.5 * ((j as f64 - 21.) / 8.).powi(2)).exp());
    let total: f64 = kernel.iter().sum();
    let kernel = kernel.map(|k| k / total);
    let mut result = Vec::with_capacity(ROWS * N);
    for row in 0..ROWS {
        let z = height(row);
        let blend = s((z - 1380.) / 9.) * s((1419. - z) / 8.);
        for (j, &[u, v]) in ring.iter().enumerate() {
            let a = u.abs();
            let [x, mut y, h] = points[row * N + j];
            if blend > 0. {
                let mean = kernel
                    .iter()
                    .enumerate()
                    .map(|(k, weight)| {
                        let station = (row + k).saturating_sub(21).min(ROWS - 1);
                        weight * points[station * N + j][1]
                    })
                    .sum::<f64>();
                y += (mean - y) * blend * s((1. - a) / 0.25);
            }
            y -= (-v).max(0.)
                * (0.18 * g(a - 0.51, 0.094) * g(h - 1405., 12.)
                    + 0.1 * g(a - 0.59, 0.14) * (h * 1.4 + x * 0.85).sin() * g(h - 1406., 13.));
            result.push(Vec3::new(x as f32, y as f32, h as f32));
        }
    }
    result
}

// Index each ring in order from the anterior midline. Sagittal strips
// span the warped ends of the plate, with one triangle at each tip.
fn faces(mut emit: impl FnMut(&[usize])) {
    for row in 0..ROWS - 1 {
        for j in 0..N {
            let a = row * N + j;
            let b = row * N + (j + 1) % N;
            emit(&[a, b, b + N, a + N]);
        }
    }
    for start in [0, (ROWS - 1) * N] {
        let vertex = |j| start + (j + N / 4) % N;
        for j in 0..N / 2 {
            let mut corners = [vertex(j), vertex(j + 1), vertex(N - j - 1), vertex(N - j)];
            let ids = if j == 0 {
                &mut corners[..3]
            } else if j == N / 2 - 1 {
                corners[2] = corners[3];
                &mut corners[..3]
            } else {
                &mut corners[..]
            };
            if start == 0 {
                ids.reverse();
            }
            emit(ids);
        }
    }
}

// Match the source's five simultaneous relaxation steps. Only polygon
// edges contribute to the mean. The rim selection is fixed up front.
fn relax_and_triangulate(points: &mut [Vec3]) -> Vec<[u32; 3]> {
    let mut edges = vec![[usize::MAX; 4]; points.len()];
    let mut triangles = Vec::with_capacity(2 * points.len() - 4);
    faces(|ids| {
        let mut a = ids[ids.len() - 1];
        for &b in ids {
            for (u, v) in [(a, b), (b, a)] {
                if points[u].z > 1422. || points[u].z < 1247. {
                    let row = &mut edges[u];
                    if !row.contains(&v) {
                        *row.iter_mut().find(|i| **i == usize::MAX).unwrap() = v;
                    }
                }
            }
            a = b;
        }
        // All quads on the approved plate split along the first diagonal.
        for pair in ids[1..].windows(2) {
            triangles.push([ids[0] as u32, pair[0] as u32, pair[1] as u32]);
        }
    });
    let mut rims = Vec::new();
    for (i, adjacent) in edges.iter_mut().enumerate() {
        let degree = adjacent.iter().take_while(|j| **j != usize::MAX).count();
        if degree > 0 {
            // The original mesh builder partitions edges by the lower
            // endpoint modulo eight, preserving first-seen order within
            // each partition. Keep that addition order for f32 rounding.
            let neighbors = &mut adjacent[..degree];
            neighbors.sort_by_key(|&j| i.min(j) % 8);
            rims.push((i, neighbors));
        }
    }
    let mut next = Vec::with_capacity(rims.len());
    for _ in 0..5 {
        next.clear();
        for (i, neighbors) in &rims {
            let sum: Vec3 = neighbors.iter().map(|&j| points[j]).sum();
            let mean = sum * (1. / neighbors.len() as f32);
            next.push(points[*i] * (1. - 0.46) + mean * 0.46);
        }
        for ((i, _), p) in rims.iter().zip(&next) {
            points[*i] = *p;
        }
    }
    triangles
}

/// Build the single closed sternum in the assembly's canonical axes.
pub fn generate() -> Vec<(String, Surface)> {
    let mut points = plate();
    let triangles = relax_and_triangulate(&mut points);
    let vertices = points
        .into_iter()
        .map(|p| [p.x, p.z, -p.y].map(|v| (f64::from(v) / 1000.) as f32))
        .collect();
    vec![(
        "Sternum".into(),
        Surface {
            vertices,
            triangles,
        },
    )]
}

/// Original polygon of each output triangle, including the four cap tips.
pub fn polygon_ids(name: &str, surface: &Surface) -> Vec<u32> {
    assert_eq!(name, "Sternum");
    let mut ids = Vec::with_capacity(surface.triangles.len());
    let mut polygon = 0;
    faces(|face| {
        ids.extend(std::iter::repeat_n(polygon, face.len() - 2));
        polygon += 1;
    });
    assert_eq!(ids.len(), surface.triangles.len());
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plate_is_closed_and_outward() {
        use glam::DVec3;
        use std::collections::HashMap;

        let parts = generate();
        assert_eq!(parts.len(), 1);
        let (name, mesh) = &parts[0];
        assert_eq!(name, "Sternum");
        assert_eq!(mesh.vertices.len(), 42224);
        assert_eq!(mesh.triangles.len(), 84444);
        let ids = polygon_ids(name, mesh);
        assert_eq!(ids.last(), Some(&42223));
        assert_eq!(
            ids.chunk_by(|a, b| a == b)
                .filter(|group| group.len() == 1)
                .count(),
            4
        );
        let mut edges = HashMap::with_capacity(mesh.triangles.len() * 3 / 2);
        let mut volume = 0.;
        for &[a, b, c] in &mesh.triangles {
            let [p, q, r] = [a, b, c]
                .map(|i| DVec3::from_array(mesh.vertices[i as usize].map(f64::from)) * 1000.);
            assert!((q - p).cross(r - p).length_squared() > 0.);
            volume += p.dot(q.cross(r)) / 6.;
            for (u, v) in [(a, b), (b, c), (c, a)] {
                let pair = edges.entry((u.min(v), u.max(v))).or_insert([0_u32; 2]);
                pair[usize::from(u > v)] += 1;
            }
        }
        assert_eq!(mesh.vertices.len() + mesh.triangles.len(), edges.len() + 2);
        assert!(edges.values().all(|n| *n == [1, 1]));
        assert!((56000.0..56200.0).contains(&volume), "{volume} mm^3");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires the private frozen assembly"]
    fn matches_frozen_sternum() {
        let (name, mesh) = generate().pop().unwrap();
        let assembly = crate::reference();
        let expected = assembly.meshes.iter().find(|m| m.name == name).unwrap();
        assert_eq!(mesh.vertices.len(), expected.vertices.len());
        assert!(
            mesh.triangles == expected.triangles,
            "triangle order or winding changed"
        );
        assert!(
            polygon_ids(&name, &mesh) == expected.polygon_indices,
            "polygon order changed"
        );
        let mut worst = 0.0_f64;
        let mut squared = 0.;
        for (&p, &q) in mesh.vertices.iter().zip(&expected.vertices) {
            let distance = Vec3::from_array(p)
                .as_dvec3()
                .distance(Vec3::from_array(q).as_dvec3())
                * 1000.;
            assert!(distance.is_finite());
            worst = worst.max(distance);
            squared += distance * distance;
        }
        let rms = (squared / mesh.vertices.len() as f64).sqrt();
        eprintln!(
            "{name}: {} vertices, {} triangles, max {worst:.9} mm, RMS {rms:.9} mm",
            mesh.vertices.len(),
            mesh.triangles.len()
        );
        // The frozen export evaluates its neutral bone transform in f32.
        // Rounding once in mm and again in metres can move the superior
        // coordinate by two f32 steps at this height, about 0.000238 mm.
        assert!(worst < 0.00025, "maximum error {worst} mm");
        assert!(rms < 0.00013, "RMS error {rms} mm");
    }
}
