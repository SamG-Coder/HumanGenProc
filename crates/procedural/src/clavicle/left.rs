//! PSN511 model/LC.py. Each station encodes X, posterior ordinate,
//! height, AP radius and vertical radius in millimetres.
use super::{Surface, bell, canonical, loft, quad, ridge};
use std::f64::consts::TAU;

const STATIONS: [[f64; 5]; 19] = [
    [19.45, -72.0, 1416.5, 9.2, 8.7],
    [20.9, -72.3, 1416.3, 11.0, 10.0],
    [24.0, -73.0, 1416.0, 11.95, 10.9],
    [28.0, -74.2, 1415.4, 11.7, 11.35],
    [34.0, -75.7, 1414.8, 10.8, 10.2],
    [42.0, -76.0, 1414.1, 9.8, 8.6],
    [52.0, -74.3, 1414.2, 8.4, 7.7],
    [64.0, -69.0, 1415.8, 8.15, 7.1],
    [78.0, -59.2, 1419.1, 8.8, 6.9],
    [90.0, -46.5, 1424.7, 9.65, 6.55],
    [103.0, -30.3, 1432.4, 10.75, 6.25],
    [113.0, -17.8, 1439.5, 12.35, 5.8],
    [121.0, -8.3, 1443.2, 13.2, 5.7],
    [130.0, -0.55, 1445.3, 13.15, 5.5],
    [138.0, 3.9, 1446.4, 12.15, 5.1],
    [147.0, 5.15, 1446.8, 11.4, 5.45],
    [152.0, 4.7, 1446.6, 10.9, 5.5],
    [154.4, 4.3, 1446.3, 10.1, 5.1],
    [155.65, 4.0, 1446.0, 8.85, 4.1],
];
pub(super) const N: u32 = 108;
const STEPS: usize = 22;

fn point([x, y, z, w, h]: [f64; 5], r: f64, t: f64) -> [f32; 3] {
    let (sin, cos) = (f64::sin, f64::cos);
    let a = cos(t);
    let b = sin(t);
    let inferior = |u: f64, sw: f64| bell(a - u, sw) * (-b).max(0.);
    let ridge = |u, width| ridge(t - u, width);
    let crest = |x0, width, angle: f64, curvature: f64, radius| {
        bell(x - x0, width) * ridge(angle + curvature * (x - x0) + 0.065 * sin(0.29 * x), radius)
    };
    let taper = ((x - 21.) / 8.).min((155.65 - x) / 5.).clamp(0., 1.);
    // Smooth triangular sternal body and subtly compressed upper table
    let mut d = 1.0
        + 0.125 * bell(x - 34.0, 20.0) * sin(3.0 * t + 0.52)
        + 0.071 * bell(x - 78.0, 36.0) * sin(3.0 * t - 1.1 + 0.023 * (x - 75.0));
    d += 0.036 * bell(x - 153.0, 6.0) * sin(3.0 * t + 0.3)
        + 0.032 * bell(x - 153.0, 5.0) * cos(6.0 * t + 0.23);
    d += 0.024 * bell(x - 136.0, 16.0) * sin(4.0 * t + 0.2);
    // Subclavian groove with flanking ridges
    let g = bell(x - 77.0, 27.0);
    let drift = 0.1 - 0.22 * sin(0.056 * (x - 61.0));
    let mut m = g
        * (-1.4 * inferior(drift, 0.35)
            + 0.44 * inferior(drift - 0.52, 0.19)
            + 0.5 * inferior(drift + 0.48, 0.19));
    // Costoclavicular impression
    m += bell(x - 39.0, 7.0)
        * (-1.45 * inferior(-0.05, 0.48)
            + 0.86 * inferior(0.57, 0.26)
            + 0.72 * inferior(-0.67, 0.2));
    // Conoid tubercle followed by anterolaterally running trapezoid line
    m += 4.25 * bell(x - 122.0, 5.2) * inferior(0.64, 0.32);
    m += 1.55 * bell(x - 135.0, 11.0) * inferior(0.59 - 0.063 * (x - 124.0), 0.21);
    // Muscular ridges on deltoid, trapezius and pectoral borders
    m += 1.05 * bell(x - 137.0, 12.0) * (-a).max(0.0).powi(10)
        + 0.86 * bell(x - 132.0, 11.0) * a.max(0.0).powi(12);
    m += 0.55 * bell(x - 53.0, 15.0) * (-a).max(0.0).powi(10);
    // Pectoral crest, anterior deltoid and posterior trapezial borders.
    let rough = bell(x - 41.0, 16.0) + bell(x - 136.0, 14.0);
    m += 1.28 * crest(61.0, 29.0, 3.30, 0.015, 0.22) + 0.63 * crest(49.0, 20.0, 2.93, 0.013, 0.15);
    m += 0.89 * crest(123.0, 17.0, 3.20, -0.018, 0.20)
        + 0.63 * crest(139.0, 12.0, 2.71, 0.008, 0.16);
    m += 1.10 * crest(133.0, 16.0, 0.25, -0.025, 0.22)
        + 0.48 * crest(140.0, 13.0, -0.32, -0.012, 0.23);
    m += 0.82 * crest(36.0, 14.0, 1.05, 0.023, 0.25) + 0.48 * crest(40.0, 11.0, 1.48, 0.034, 0.17);
    m += 0.7 * crest(84.0, 32.0, 6.02, -0.008, 0.19) - 0.95 * crest(87.0, 1.4, 5.64, -0.1, 0.086);
    // Axially biased irregular cortical relief and raised attachment lips
    let u = t + 0.09 * sin(x * 0.167 + cos(t * 4.0)) + 0.013 * x;
    m += taper
        * ((0.10 + 0.06 * rough) * sin(10.0 * u + 0.26 * x)
            + 0.087 * cos(14.0 * u - 0.18 * x)
            + 0.06 * sin(21.0 * u + 0.23 * x)
            + 0.045 * cos(8.0 * t + 0.91 * x));
    m += taper
        * rough
        * (0.075 * sin(28.0 * u - 0.4 * x) * cos(x * 0.94) + 0.055 * sin(31.0 * t + 1.7 * x));
    m += 0.82 * bell(x - 151.0, 2.5) * ridge(3.28, 0.47)
        + 0.68 * bell(x - 153.0, 2.1) * ridge(0.38, 0.61);
    m += 0.56 * bell(x - 28.0, 4.0) * ridge(1.48, 0.88);
    m += 0.52 * crest(105.0, 23.0, 2.93, -0.013, 0.145)
        - 0.39 * crest(112.0, 20.0, 2.61, 0.008, 0.14);
    m -= 0.76 * bell(x - 136.0, 5.8) * ridge(1.48, 0.51);
    let dy = r * (w * d + m) * a;
    let dz =
        r * ((h * d + m) * b + a * (1.63 * bell(x - 42.0, 26.0) - 1.6 * bell(x - 126.0, 22.0)));
    // Medial saddle facet and anteroinferior relief near sternum
    let mut dx = bell(x - 19.45, 4.0) * (0.64 * (dy / 10.0).powi(2) - 0.34 * (dz / 10.0).powi(2));
    dx += ((-dz - 4.3) / 1.1).exp().ln_1p() * 1.1 * 1.27 * ((45.0 - x) / 20.0).clamp(0.0, 1.0);
    if x == 155.65 {
        let bump = |a: f64, b: f64| (-a * a - b * b).exp();
        dx = 0.36 * (1.0 - r * r)
            + r * r * (0.23 * sin(4.0 * t + 0.2) + 0.14 * sin(7.0 * t))
            + 0.19 * r * sin(t)
            + 0.09 * r * cos(t) * sin(2.7 * dy + dz) * cos(3.0 * dz);
        // Reported AC macroporosity, representative depressions, positions unknown
        for [cy, cz, s, dep] in [
            [-4.7, 1.0, 0.88, 0.73],
            [-2.5, 0.1, 0.72, 0.51],
            [1.9, -1.8, 0.86, 0.68],
            [4.9, -0.5, 1.10, 0.76],
            [3.9, 1.6, 0.65, 0.38],
            [-0.2, 1.95, 0.51, 0.26],
        ] {
            dx -= dep * bump((dy - cy) / s, (dz - cz) / s);
        }
    }
    canonical(x + dx, y + dy, z + dz + 3. * bell(x - 124., 13.))
}

// Original articular caps have unequal radial subdivisions.
pub(super) fn generate() -> Surface {
    let stations = STATIONS.map(|[x, y, z, w, h]| {
        [
            x,
            y - 3.1 * bell(x - 60., 22.) + 2. * bell(x - 133., 12.),
            z - 1.28 * bell(x - 55., 22.) + 1.7 * bell(x - 112., 15.),
            w * (1. + 0.065 * bell(x - 35., 8.) - 0.062 * bell(x - 84., 14.)),
            h,
        ]
    });
    let first = stations[0];
    let last = stations[stations.len() - 1];
    let shaft = (stations.len() - 1) * STEPS;
    let count = (14 + shaft + 26) * N as usize;
    let mut mesh = Surface {
        vertices: Vec::with_capacity(count + 2),
        triangles: Vec::with_capacity(2 * count),
    };
    let mut ring = |profile, r| {
        let offset = mesh.vertices.len() as u32;
        for j in 0..N {
            mesh.vertices
                .push(point(profile, r, TAU * f64::from(j) / f64::from(N)));
        }
        if offset != 0 {
            for j in 0..N {
                let a = offset + j;
                let b = offset + (j + 1) % N;
                quad(&mut mesh, [a - N, b - N, b, a]);
            }
        }
    };
    for i in 1..15 {
        ring(first, f64::from(i) / 15.);
    }
    for i in 0..shaft {
        ring(loft(&stations, i, STEPS), 1.);
    }
    for i in (1..=26).rev() {
        ring(last, f64::from(i) / 26.);
    }
    let pole = count as u32;
    mesh.vertices.push(canonical(19.45, first[1], first[2]));
    mesh.vertices.push(canonical(156.01, last[1], last[2]));
    for j in 0..N {
        let k = (j + 1) % N;
        mesh.triangles.push([pole, k, j]);
        mesh.triangles.push([pole + 1, pole - N + j, pole - N + k]);
    }
    mesh
}
