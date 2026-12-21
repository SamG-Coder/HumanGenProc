//! Anatomical relief after refinement, before the final edge collapse.
//! Coordinates and all normal displacements remain in study millimetres.

use crate::field_math::{cos, exp, sin};
use crate::voxel;
use glam::Vec3;

fn g(x: f32) -> f32 {
    exp(-x * x)
}
fn ramp(x: f32) -> f32 {
    x.clamp(0., 1.)
}

fn displacement([x, y, z]: [f32; 3], right: bool) -> f32 {
    // Inclined anatomical neck and the estimated lip of the articular cap.
    let dist = ((x - 175.).powi(2) + y * y + (z - 1409.).powi(2)).sqrt();
    let axis = if right {
        -0.681 * (x - 175.) + 0.278 * y + 0.677 * (z - 1409.)
    } else {
        -0.668 * (x - 175.) + 0.329 * y + 0.666 * (z - 1409.)
    };
    let cap = g((dist - 23.) / 2.7) * g((z - 1408.) / 34.);
    let neck = axis - 6.5 + 0.72 * sin((z - 1398.) * 0.22) + 0.45 * cos(y * 0.43);
    let mut offset = cap * (0.48 * g((neck - 1.7) / 1.12) - 1.06 * g(neck / 1.39));
    offset += if right {
        0.68 * g((neck - 1.55) / 1.15)
            * g((x - 164.) / 9.)
            * g((y - 12.) / 10.)
            * g((z - 1395.) / 10.)
    } else {
        0.55 * g((neck - 1.7) / 1.2) * g((x - 175.) / 6.5) * g((y - 21.) / 6.)
    };

    // Facets of the greater and lesser tubercles.
    offset -= 0.75 * g((z - 1416. + 0.43 * y) / 1.5) * g((x - 204.) / 6.8) * g((y - 2.) / 11.);
    offset -= 0.54 * g((z - 1405. + 0.23 * y) / 1.4) * g((x - 204.) / 5.1) * g((y - 7.) / 7.);
    offset -= 0.81
        * g((x - 174. + 0.16 * (z - 1406.)) / 1.55)
        * g((z - 1407.) / 8.8)
        * g((y + 23.) / 4.1);

    // Distal fossae and capitulum.
    offset -= 0.68
        * g((z - 1121. - 0.025 * (x - 201.).powi(2)) / 0.92)
        * g((x - 201.) / 8.)
        * g((y - 1.) / 4.4);
    offset -= 0.75
        * g((z - 1120. - 0.022 * (x - 220.).powi(2)) / 0.96)
        * g((x - 220.) / 7.)
        * g((y - 1.) / 5.);
    offset -=
        0.75 * g((x - 230. + 0.09 * (z - 1112.)) / 1.15) * g((z - 1112.) / 9.) * g((y - 2.) / 5.);
    offset -= 0.55
        * g((z - 1119. - 0.03 * (x - 204.).powi(2)) / 1.25)
        * g((x - 204.) / 10.)
        * g((y - 22.) / 5.);

    // Two tapering branches of the deltoid insertion.
    let (cx, cy, cz, angle) = if right {
        (211., 4.5, 1258., 0.168)
    } else {
        (208., 7., 1255., 0.175)
    };
    for side in [-1., 1.] {
        let dy = y - cy - side * (z - cz) * angle;
        offset += g((x - cx) / 4.7)
            * g((z - 1279.) / 24.)
            * (0.83 * g(dy / 1.15) - 0.41 * g((dy + side * 1.9) / 0.84));
    }

    // Reduce roughness at articulating surfaces before adding cortical ridges.
    let mut raw = ramp((6.5 - axis) / 6.) * ramp((z - 1365.) / 24.)
        + ramp((z - 1120.) / 12.) * ramp((1390. - z) / 25.) * 0.24;
    raw += ramp((1148. - z) / 20.) * ramp((z - 1117.) / 9.) * 0.78;
    raw += g((x - 183.) / 5.8) * g((z - 1118.) / 7.) + g((x - 233.) / 4.6) * g((z - 1119.) / 7.);
    let (u, v, ridge, roughness, strength) = if right {
        (x + 0.12 * z, y - 0.087 * z, 211., 0.17, 0.24)
    } else {
        (x + 0.11 * z, y - 0.09 * z, 209., 0.139, 0.16)
    };
    raw += 1.35 * g((x - ridge) / 4.8) * g((z - 1280.) / 26.);
    offset += raw
        * (roughness
            * sin(u * 1.3 + v * 0.79 + 0.46 * sin(z * 0.38))
            * sin(v * 1.67 - u * 0.4 + z * 0.23)
            + 0.095 * sin(2.1 * u - 0.6 * v + 0.48 * z) * cos(1.3 * v - 0.97 * z)
            + 0.105 * cos(0.91 * u + v * 0.9 + z * 0.08));
    offset += strength
        * g((x - ridge) / 4.1)
        * g((z - 1277.) / 27.)
        * sin(y * 2.9 + 0.32 * z + 0.65 * sin(z * 0.47));
    offset
}

pub(super) fn sculpt(vertices: &mut [[f32; 3]], quads: &[[u32; 4]], right: bool) {
    let normals = voxel::normals(vertices, quads.iter().map(|q| q.as_slice()));
    for (p, n) in vertices.iter_mut().zip(normals) {
        *p = (Vec3::from(*p) + n * displacement(*p, right)).to_array();
    }
}
