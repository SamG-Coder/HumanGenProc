//! PSN 511 hyoid, following model/hyoid.py. Generate seven separate
//! shells, unite them at the original voxel spacing and add relief after
//! simplification. Geometry stays in study millimetres until registration.
use crate::{Surface, decimate, ossicles::field, voxel};
use glam::Vec3;

mod lesser;
mod sweep;
#[cfg(test)]
mod tests;

fn tubercle(mesh: &mut Surface, side: f64) {
    let parts = [
        field::ellipsoid([side * 18.86, 29.75, 4.96], [1.8, 1.83, 1.94], 0.63),
        field::ellipsoid([side * 17.4, 30.2, 5.16], [1.07, 1.37, 1.47], 0.63),
    ];
    let (vertices, faces) = field::mesh(&parts, 0.19);
    let offset = mesh.vertices.len() as u32;
    mesh.vertices.extend(vertices);
    for face in faces {
        sweep::quad(mesh, face.map(|id| id + offset))
    }
}

fn shells() -> Surface {
    let mut base = Surface {
        vertices: Vec::new(),
        triangles: Vec::new(),
    };
    sweep::body(&mut base);
    for side in [-1., 1.] {
        sweep::greater(&mut base, side);
        lesser::build(&mut base, side);
        tubercle(&mut base, side);
    }
    base
}

fn sculpt() -> (Surface, Vec<u32>) {
    let base = shells();
    let (mut vertices, quads, edges) = voxel::remesh(&base.vertices, &base.triangles, 0.133, true);
    voxel::smooth(&mut vertices, &edges, 0.68, 9);
    decimate::collapse_quads_with_edges(vertices, quads, edges, 0.165, false)
}

fn relief(mesh: &mut Surface, ids: &[u32]) {
    // Recreate the original polygons before computing corner angles so
    // temporary display diagonals do not contribute to the normals.
    let mut polygons = Vec::new();
    let mut i = 0;
    while i < ids.len() {
        let [a, b, c] = mesh.triangles[i];
        if ids.get(i + 1) == Some(&ids[i]) {
            let [x, y, z] = mesh.triangles[i + 1];
            polygons.push(if x == a { [a, b, c, z] } else { [a, b, y, c] });
            i += 2;
        } else {
            polygons.push([a, b, c, u32::MAX]);
            i += 1;
        }
    }
    let normals = voxel::normals(
        &mesh.vertices,
        polygons
            .iter()
            .map(|p| if p[3] == u32::MAX { &p[..3] } else { &p[..] }),
    );
    for (point, n) in mesh.vertices.iter_mut().zip(normals) {
        let [x, y, z] = point.map(f64::from);
        let mut depth =
            0.045 * (2.3 * x + 0.2 * z).sin() * (2.62 * y + z).sin() * (1.66 * z - 0.6 * x).cos();
        depth += 0.026 * (3.41 * x + y).sin() * (4.32 * y + z).cos() * (4.26 * z - x).sin();
        depth += 0.067
            * (7.4 * x + 0.61 * z + 0.24 * (3. * x).sin()).sin()
            * (-((z + 0.75) / 3.75).powi(2)).exp()
            * f64::from((-n.y).max(0.)).powi(2);
        *point = (Vec3::from(*point) + n * depth as f32 + Vec3::new(0., -54., 1497.)).to_array();
    }
    // Surface displacement can change a quad's display diagonal.
    mesh.triangles.clear();
    for [a, b, c, d] in polygons {
        if d == u32::MAX {
            mesh.triangles.push([a, b, c])
        } else {
            sweep::quad(mesh, [a, b, c, d])
        }
    }
}

/// Build the suspended hyoid with the post-collapse polygon grouping.
pub fn generate_with_polygons() -> Vec<(String, Surface, Vec<u32>)> {
    let (mut mesh, ids) = sculpt();
    relief(&mut mesh, &ids);
    for p in &mut mesh.vertices {
        let [x, y, z] = *p;
        // The frame-240 Hyoid glide transform is the identity up to
        // single-precision pose arithmetic. Its only translation surviving
        // rounding at this scale is -2^-17 mm on the study Y axis.
        let y = y - 2.0_f32.powi(-17);
        *p = [x, z, -y].map(|v| (f64::from(v) / 1000.) as f32);
    }
    vec![("Hyoid".to_owned(), mesh, ids)]
}
