//! PSN511 C1 atlas from model/atlas.py and model/atlas_iso.py.
//! Construct in millimetres around the 1580 mm plane, then apply the
//! original facet shaping and attachment relief before edge collapse.

use crate::{Surface, decimate, voxel};
use glam::{DVec3, Vec3};

mod field;
#[cfg(test)]
mod tests;
mod weld;

fn ramp(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn bump<const N: usize>(q: [f64; N]) -> f64 {
    (-q.into_iter().map(|v| v * v).sum::<f64>()).exp()
}

fn sculpt(point: [f32; 3], normal: Vec3) -> [f32; 3] {
    let [signed_x, y, z] = point.map(f64::from);
    let x = signed_x.abs();
    let side = if x == 0. { 0. } else { signed_x.signum() };
    let mut p = DVec3::new(signed_x, y, z);

    // Tilt the superior facet and scoop the inferior surface.
    let v = y - 8.;
    let u = x - 16. - 0.25 * v;
    p.z += 0.29 * (u / 3.).tanh() * ramp((z - 5.) / 4.) * bump([v / 10.]);
    let lower = ramp((-z - 4.) / 3.7) * ramp((11. - (x - 14.).hypot(v)) / 5.);
    p.z += lower * (-0.08 * (x - 14.) - 0.18 * bump([(x - 14.) / 6., v / 5.]));

    // Arch convexity and lateral flare.
    let tip = ramp((x - 26.) / 11.);
    p.x += side * (-2.32 * tip + 0.42 * bump([(x - 12.) / 4., v / 3., (z - 7.) / 3.]));
    p.y += 0.34 * bump([(x - 33.) / 5., (y - 10.) / 6.]) * (v * 0.67).sin()
        - 0.68 * bump([(x - 8.) / 5., (y - 31.) / 5., z / 3.]);
    p.z -= 1.35 * tip;
    p.z += 0.42 * ((x - 1.4) * 0.33).sin() * ramp((y - 18.) / 9.);

    // Posterior tubercle, alar wings, anterior arch and muscle insertions.
    let mut h = 0.22 * bump([(x - 1.74) / 0.9, (y - 35.32) / 2.5, z / 3.])
        - 0.23 * bump([x, (y - 36.) / 2., z / 3.]);
    h += 0.26 * bump([(x - 1.65) / 0.91, (y + 8.) / 2., (z + 0.25) / 3.4]);
    h += 0.14
        * (2.35 * x + 0.4 * y + 0.55 * z).sin()
        * bump([(x - 33.) / 3., (y - 12.) / 4., (z + 1.) / 5.]);
    h +=
        0.16 * (3.52 * x + y * 0.43).cos() * bump([(x - 9.) / 6., (y - 28.) / 5., (z - 3.2) / 2.1]);
    h -= 0.4 * bump([(x - 12.96) / 1.5, (y + 0.1) / 1.5, (z - 0.7) / 1.48]);

    // Preserve the recipe's decimal frequency and signed X phase.
    let rough = (signed_x * 1.12 + y * 0.42).sin() * (z * 1.76 + 0.32 * y).cos()
        + 0.42 * (signed_x * (314. / 100.) - y * 1.38 + z * 0.96).sin();
    h += 0.082
        * rough
        * (1. - ramp((z.abs() - 4.1) / 3.7))
        * (1. - 0.92 * bump([x / 5., (y + 1.3) / 2.7]));
    p += normal.as_dvec3() * h;
    p.z += 1580.;
    p.as_vec3().to_array()
}

/// Generate the atlas in canonical metres with one polygon ID per triangle.
pub fn generate_with_polygons() -> Vec<(String, Surface, Vec<u32>)> {
    let mut mesh = field::contour();
    let edges = weld::clean(&mut mesh);
    weld::relax(&mut mesh.vertices, &edges);
    let normals = voxel::normals(&mesh.vertices, mesh.triangles.iter().map(|f| f.as_slice()));
    for (p, normal) in mesh.vertices.iter_mut().zip(normals) {
        *p = sculpt(*p, normal);
    }
    let (mut mesh, _) = decimate::collapse_with_edges(mesh, edges, 0.28);
    for p in &mut mesh.vertices {
        let [x, y, z] = *p;
        *p = [x / 1000., z / 1000., -y / 1000.];
    }
    let ids = (0..mesh.triangles.len() as u32).collect();
    vec![("C1".into(), mesh, ids)]
}
