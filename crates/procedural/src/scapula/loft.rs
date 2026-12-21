//! The five independent surfaces from PSN511/model/LS.py, prior to
//! combining the solids and applying cortical relief.

use super::{Surface, g, split};
use crate::voxel::cap;
use std::f64::consts::TAU;

// Height, medial and lateral extent of the blade in millimetres.
const BLADE: [[f64; 3]; 15] = [
    [1278., 78., 82.],
    [1281., 73., 86.],
    [1291., 68., 92.],
    [1315., 61., 102.],
    [1340., 52., 111.],
    [1361., 46., 121.],
    [1378., 44., 133.],
    [1390., 45., 142.],
    [1408., 48., 144.],
    [1420., 51., 139.],
    [1425., 52., 127.],
    [1429., 53., 104.],
    [1437., 54., 79.],
    [1444., 56., 66.],
    [1446., 58., 62.],
];

// Lateral position, posterior rise, lateral rise and vertical rise.
const SPINE: [[f64; 4]; 8] = [
    [47., 2., 0., 2.],
    [58., 8., 2., 4.],
    [73., 16., 6., 6.],
    [86., 19., 10., 7.],
    [98., 19., 13., 9.],
    [111., 19., 17., 10.],
    [119., 16., 19., 12.],
    [124., 10., 18., 15.],
];

// Section centre and two radius vectors for each process.
const ACROMION: [[f64; 9]; 10] = [
    [121., 79., 1409., 1., 3., -1., 0., 0., 2.],
    [130., 71., 1411., 4., 5., -1., 0., 0., 4.8],
    [137., 62., 1416., 7., 4., -1., 0., 0., 5.4],
    [142., 51., 1421., 8., 4., -3., 0., 0., 5.],
    [148., 40., 1430., 10., 5., -3., 0., 0., 5.],
    [156., 32., 1440., 13., 6., -2., 0., 0., 5.],
    [170., 21., 1445., 12., 4., -2., 0., 0., 5.],
    [170., 6., 1446., 11.5, 1., 0., 0., 0., 5.],
    [168., -2., 1445., 10., 0., 0., 0., 0., 5.],
    [166., -6., 1445., 5., 0., 0., 0., 0., 3.],
];

const CORACOID: [[f64; 9]; 8] = [
    [131., 34., 1407., 9., 0., 0., 0., 0., 8.],
    [132., 23., 1418., 9., 0., 0., 0., 0., 10.],
    [130., 13., 1427., 8., 0., 0., 0., 0., 9.],
    [126., 0., 1430., 8., 0., 1., 0., 0., 6.],
    [127., -12., 1428., 7., 0., 2., 0., 0., 5.],
    [132., -22., 1422., 6., 1., 1., 0., 0., 4.6],
    [140., -28., 1420., 4., 5., 1., 0., 0., 5.2],
    [144., -29., 1420., 1., 2., 0., 0., 0., 2.],
];

// Centre, relative radius and lip depth of the glenoid fossa and neck.
const GLENOID: [[f64; 5]; 10] = [
    [127., 42., 1405., 0.47, 0.],
    [134., 28., 1406., 0.69, 0.],
    [138., 17., 1405., 0.73, 0.],
    [143., 10., 1407., 0.90, 0.],
    [149., 6., 1407., 1.016, 0.],
    [154., 6., 1407., 1.01, 1.],
    [154., 6., 1407., 0.90, 1.],
    [151., 6., 1407., 0.72, 1.],
    [150., 6., 1407., 0.41, 1.],
    [149.7, 6., 1407., 0.10, 1.],
];

fn bed(x: f64, z: f64) -> f64 {
    let dz = z - 1330.;
    109.8 - 0.192 * dz - 0.00118 * dz * dz + 4.4 * g(z - 1297., 25.)
        - 11. * g(z - 1443., 37.)
        - 0.0071 * (x - 52.).max(0.).powi(2)
        + 3.6 * g(x - 84., 25.) * g(z - 1350., 48.)
        - 4. * g(x - 85., 33.) * g(z - 1414., 16.)
}

fn blade([height, cx, radius, _, _]: [f64; 5], j: usize) -> [f64; 3] {
    let (sin, cos) = ((TAU / 180.) * j as f64).sin_cos();
    let x = cx + radius * sin;
    let h = -cos;
    let u = 0.5 * (1. + sin);
    let z = height - 7.4 * g(x - 114., 5.7) * g(height - 1429., 12.);
    let mut t = 1.55
        + 2.5 * g(x - 114., 11.) * g(z - 1419., 14.)
        + 1.8 * g(u - 0.047, 0.04)
        + 5.6 * g(u - 0.925, 0.088)
        + 3.7 * g(z - 1290., 15.)
        + 3. * g(z - 1404., 19.) * u.powi(3);
    if h < 0. {
        // Three oblique tendon slips converge toward the lateral neck.
        for (offset, slope) in [(1367., 0.58), (1347., 0.68), (1322., 1.03)] {
            let delta = z - (offset + (x - 59.) * slope - 0.002 * (x - 76.).powi(2));
            t += (1.9 + 0.45 * (x * 0.18 + offset).sin())
                * g(delta, 2.9 + 0.68 * (x * 0.19 + offset).cos())
                * g(x - 79., 31.)
                * g(u - 0.4, 0.42);
        }
        t += 1.05 * g(z - 1386. - 0.18 * (x - 53.), 5.) * g(x - 75., 30.);
    } else {
        t += 2.6 * g(u - 0.715, 0.061) * g(z - 1354., 43.);
        t += 2.8 * g(u - 0.30, 0.16) * g(z - 1340., 41.);
        t += 2.9 * g(u - 0.88, 0.14) * g(z - 1303., 17.);
        t += 1.9 * g(z - 1417. - 0.35 * (x - 53.), 4.8) * g(x - 71., 28.);
        t += 2.8 * g(z - 1382. - 0.25 * (x - 50.), 9.) * g(x - 79., 32.);
    }
    t = 1.32 + (t - 1.32) * (1. - g(z - 1278., 7.)) * (1. - 0.86 * g(z - 1446., 8.));
    [x, bed(x, z) + t * h.abs().powf(0.28).copysign(h), z]
}

fn spine([x, dy, dx, h]: [f64; 4], j: usize) -> [f64; 3] {
    let z = 1381. + 0.28 * (x - 46.) + 2.1 * ((x - 46.) * 0.092).sin() + 1.25 * (0.104 * x).sin();
    let (sign, t) = if j < 32 {
        (1., j as f64 / 31.)
    } else {
        (-1., (63 - j) as f64 / 31.)
    };
    let width = (1.7 + 3.1 * (1. - t).powi(4) + (1.8 + 1.15 * g(x - 81., 9.)) * g(t - 0.89, 0.1))
        * ((x - 44.) / 10.).min(1.);
    [
        x + dx * t,
        bed(x, z) + dy * t,
        z + h * t.powf(1.6) + sign * width,
    ]
}

fn process(row: [f64; 9], j: usize) -> [f64; 3] {
    let (s, c) = (j as f64 * (TAU / 52.)).sin_cos();
    std::array::from_fn(|i| row[i] + row[i + 3] * c + row[i + 6] * s)
}

fn glenoid([x, y, z, r, depth]: [f64; 5], j: usize) -> [f64; 3] {
    let a = j as f64 * (TAU / 52.);
    let (s, c) = a.sin_cos();
    let dy = r * (13. - 3.3 * s + 0.5 * (3. * a).sin() - 1.4 * g(a - 2.8, 0.32)) * c;
    let dz = r * 19. * s - 3.2 * g(x - 138., 6.) * (-s).max(0.).powi(4);
    [
        x + 0.23 * dy - 0.04 * dz + depth * (r - 0.8).max(0.) * (5. * a).cos(),
        y + dy,
        z + dz,
    ]
}

fn catmull_rom<const N: usize>(keys: &[[f64; N]], steps: usize) -> impl Iterator<Item = [f64; N]> {
    let last = keys.len() - 1;
    (0..=last * steps).map(move |sample| {
        let k = sample / steps;
        let u = (sample % steps) as f64 / steps as f64;
        std::array::from_fn(|j| {
            let [p, q, r, t] =
                [k.saturating_sub(1), k, (k + 1).min(last), (k + 2).min(last)].map(|i| keys[i][j]);
            q + 0.5 * u * (r - p + u * (2. * p - 5. * q + 4. * r - t + u * (3. * (q - r) + t - p)))
        })
    })
}

fn append<const N: usize>(
    mesh: &mut Surface,
    rows: impl IntoIterator<Item = [f64; N]>,
    segments: u32,
    reverse: bool,
    sample: fn([f64; N], usize) -> [f64; 3],
) {
    let start = mesh.vertices.len() as u32;
    for row in rows {
        let next = mesh.vertices.len() as u32;
        mesh.vertices
            .extend((0..segments).map(|j| sample(row, j as usize).map(|x| x as f32)));
        if next > start {
            for j in 0..segments {
                let a = next + j;
                let b = next + (j + 1) % segments;
                let mut corners = [a - segments, b - segments, b, a];
                if reverse {
                    corners.swap(1, 3);
                }
                mesh.triangles.extend(split(&mesh.vertices, corners));
            }
        }
    }
    let end = mesh.vertices.len() as u32;
    let first: Vec<u32> = (start..start + segments).rev().collect();
    let last: Vec<u32> = (end - segments..end).collect();
    for mut ring in [first, last] {
        if reverse {
            ring[1..].reverse();
        }
        cap::close(mesh, ring);
    }
}

pub(super) fn construct() -> Surface {
    let mut mesh = Surface {
        vertices: Vec::with_capacity(33_812),
        triangles: Vec::with_capacity(67_604),
    };
    let keys = BLADE.map(|[z, a, b]| [z, 0.5 * (a + b), 0.5 * (b - a), 0., 0.]);
    let sections = (0..=(keys.len() - 1) * 10).map(|step| crate::clavicle::loft(&keys, step, 10));
    append(&mut mesh, sections, 180, false, blade);
    // The spine is the only loft whose section direction points inward.
    append(&mut mesh, catmull_rom(&SPINE, 8), 64, true, spine);
    for keys in [&ACROMION[..], &CORACOID] {
        append(&mut mesh, catmull_rom(keys, 5), 52, false, process);
    }
    append(&mut mesh, GLENOID, 52, false, glenoid);
    mesh
}
