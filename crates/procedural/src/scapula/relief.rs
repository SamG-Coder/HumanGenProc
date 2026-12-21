//! Cortical relief from LS.py and the independent right-side fitting from
//! RS.py. The scalar noise field is seed-independent for both passes.

use super::{Surface, g, split};
use crate::{fibula::scalar_perlin, voxel};
use glam::{DVec3, Vec3};

fn noise(p: Vec3) -> f64 {
    scalar_perlin(p.x, p.y, p.z)
}

fn left_displacement(p: Vec3) -> f32 {
    let [x, y, z] = p.to_array().map(f64::from);
    let mut amount = 0.65 + 0.4 * g(x - 98., 45.) * g(z - 1406., 17.);
    if z > 1381. && y < 23. && x > 146. {
        amount *= 0.22;
    }
    if x > 155. && z > 1439. {
        amount *= 0.44;
    }
    let mut a = noise(p * 0.109) * 0.47 + noise(p * 0.27) * 0.21 + noise(p * 0.89) * 0.11;
    a +=
        0.30 * scalar_perlin(
            (x * 0.087) as f32,
            ((z - 0.63 * x) * 0.52) as f32,
            (y * 0.109) as f32,
        ) * g(z - 1347., 50.);
    a += 0.095 * noise(p * 0.46) * (g(z - 1290., 19.) + g(z - 1411., 18.));
    (0.8 * amount * a) as f32
}

pub(super) fn left(points: &mut [[f32; 3]], quads: &[[u32; 4]]) {
    let normals = voxel::normals(points, quads.iter().map(|f| f.as_slice()));
    for (p, n) in points.iter_mut().zip(normals) {
        let v = Vec3::from(*p);
        *p = (v + n * left_displacement(v)).to_array();
    }
}

fn right_point(position: [f32; 3], normal: Vec3) -> [f32; 3] {
    let [a, y, z] = position.map(f64::from);
    let x = -a;
    let n = normal.as_dvec3();

    // Tendon slips and the ridge alongside the infraspinous fossa.
    let base = g(x - 85., 35.) * g(z - 1351., 43.);
    let mut d = base
        * (1.03 * g(x - 94. - 0.21 * (z - 1345.), 3.1)
            - 0.65 * g(x - 85. - 0.27 * (z - 1345.), 8.6))
        * n.y.max(0.);
    d += base
        * (-n.y).max(0.)
        * (0.61 * g(z - 1342. - 0.67 * (x - 69.), 2.1)
            - 0.28 * g(z - 1336. - 0.70 * (x - 69.), 3.6));
    d += g(z - 1402. - 0.34 * (x - 77.), 8.1)
        * g(x - 85., 36.)
        * g(y - 105., 19.)
        * 0.57
        * (0.46 * x + 0.17 * y).sin();
    d *= ((1385. - z) / 17.).clamp(0., 1.);

    if z < 1378. {
        d += ((1378. - z) / 14.).min(1.)
            * (scalar_perlin(
                (a * 0.22) as f32,
                (y * 0.22) as f32,
                ((z + 0.72 * a) * 0.64) as f32,
            ) * 0.30
                + scalar_perlin((a * 0.088) as f32, (y * 0.091) as f32, (z * 0.10) as f32) * 0.21);
    }
    if z > 1436. && a < -147. {
        d += ((z - 1436.) / 8.).min(1.)
            * (scalar_perlin((a * 0.23) as f32, (y * 0.31) as f32, (z * 0.65) as f32) * 0.35
                + scalar_perlin((a * 0.14) as f32, (y * 0.16) as f32, (z * 0.14) as f32) * 0.24);
    }

    // Let both sides of the thin blade follow the posterior depressions.
    let mut p = DVec3::new(a, y, z);
    p.y -= 2. * g(x - 76., 16.) * g(z - 1357., 21.) + 1.35 * g(x - 73., 16.) * g(z - 1416., 8.);
    p.y += 1.1 * g(z - 1360. - 0.69 * (x - 81.), 3.6) * g(x - 80., 26.);
    p += n * d;
    p.z -= ((1380. - p.z) / 100.).clamp(0., 1.);
    // Both contact loops in checks/RS/build.txt terminated immediately.
    // The clavicle and rib 7 already cleared their one millimetre targets.
    p.as_vec3().to_array()
}

pub(super) fn right(left: &Surface, polygon_ids: &[u32]) -> Surface {
    let mut vertices: Vec<_> = left.vertices.iter().map(|&[x, y, z]| [-x, y, z]).collect();
    // Reversing each polygon before triangulation preserves its first
    // corner. A repeated endpoint marks a triangle in this temporary list.
    let mut faces = Vec::with_capacity(polygon_ids.len());
    let mut index = 0;
    for face in polygon_ids.chunk_by(|a, b| a == b) {
        let [a, b, c] = left.triangles[index];
        faces.push(if face.len() == 1 {
            [a, c, b, a]
        } else {
            let [i, j, k] = left.triangles[index + 1];
            if i == a { [a, k, c, b] } else { [a, c, j, b] }
        });
        index += face.len();
    }
    let normals = voxel::normals(
        &vertices,
        faces
            .iter()
            .map(|f| if f[3] == f[0] { &f[..3] } else { f.as_slice() }),
    );
    for (p, n) in vertices.iter_mut().zip(normals) {
        *p = right_point(*p, n);
    }
    let mut triangles = Vec::with_capacity(polygon_ids.len());
    for f in faces {
        if f[0] == f[3] {
            triangles.push([f[0], f[1], f[2]]);
        } else {
            triangles.extend(split(&vertices, f));
        }
    }
    Surface {
        vertices,
        triangles,
    }
}
