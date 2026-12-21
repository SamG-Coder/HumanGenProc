use super::{Surface, band, cut, ellipsoid, g, profile, square, union};
use crate::field_math::{atan2, cos, hypot, sin};

const SHAPE: [usize; 3] = [183, 227, 889];
const ORIGIN: [f64; 3] = [-243., -26., 840.];
const STEP: f64 = 0.34;

pub(super) fn build() -> Surface {
    // RU used a double-precision open grid, cast to single after sampling.
    let [xs, ys, zs] = std::array::from_fn(|axis| {
        (0..SHAPE[axis])
            .map(|i| (ORIGIN[axis] + i as f64 * STEP) as f32)
            .collect::<Vec<_>>()
    });
    let rows: Vec<_> = zs.iter().copied().map(profile::right).collect();
    band::marching_cubes_with(SHAPE, ORIGIN, STEP, |[i, j, k]| {
        field([xs[i], ys[j], zs[k]], rows[k])
    })
}

fn field(point: [f32; 3], [cx, cy, a, b]: [f32; 4]) -> f32 {
    let [x, y, z] = point;
    let blob = |centre, radii| ellipsoid(point, centre, radii);
    let (u, v) = ((x - cx) / a, (y - cy) / b);
    let shaft = (u * u + v * v).sqrt();
    let angle = atan2(v, u) - 1.38 + (z - 960.) * 0.002;
    let tri = 0.106 * cos(3. * angle) + 0.03 * cos(6. * angle);
    let mut d = (shaft - 1. - g((z - 981.) / 93.) * tri) * a;
    d += square((z - 1125.).max(0.)) * 0.16 + square((860. - z).max(0.)) * 0.2;

    // Articular head, tilted styloid, tendon groove and fovea.
    d = union(d, blob([-228., -10., 862.], [9.4, 9.5, 8.6]), 2.);
    d = union(
        d,
        blob([-221. - 0.12 * (z - 853.), -5.7, 856.2], [3.05, 3.3, 8.5]),
        2.05,
    );
    d = cut(d, blob([-224.4, -1.3, 860.], [2.52, 3.54, 13.]), 1.05);
    d = cut(d, blob([-224.5, -8.3, 852.95], [2.22, 3.15, 3.16]), 1.);
    d += 0.54 * g((z - 868.) / 1.6) * g((y + 15.) / 5.);
    d -= 0.55 * g((z - 868.) / 15.) * g((x + 220.6) / 2.11) * g((y + 5.) / 2.8);
    d += 0.48 * g((x - cx - 1.9) / 2.3) * g((y - cy + b) / 2.7) * g((z - 895.) / 19.);

    // Supinator ridge, hollow under the radial facet and sublime tubercle.
    d -= 1.25
        * g((x - cx + a) / 3.4)
        * g((y - cy - 3.05 - 0.113 * (z - 1065.)) / 2.1)
        * g((z - 1061.) / 24.);
    d += 0.75 * g((x - cx + a) / 3.7) * g((y - cy + 2.49) / 3.5) * g((z - 1063.) / 19.);
    d = union(d, blob([-190.7, 6.1, 1089.], [3.85, 5.5, 6.3]), 2.8);

    // Brachialis attachment and anterior crest.
    let anterior = 3.4 - 0.405 * (z - 1073.);
    d = union(
        d,
        blob(
            [-199.15 + 0.087 * (z - 1076.), anterior, 1076.],
            [4.51, 3.84, 17.],
        ),
        2.75,
    );
    let width = ((z - 1060.) * 0.22).clamp(1.45, 7.2);
    let front = g((y - anterior + 2.5) / 5.8) * g((z - 1079.) / 16.);
    d -= front
        * (1.03 * g(((x + 199.7).abs() - width) / 1.15)
            + 0.155 * sin(3.73 * x + 0.3 * z + 0.28 * y));

    // Forward lip of the coronoid and rounded olecranon.
    d = union(
        d,
        blob(
            [-200.4, 1.5 - 0.63 * (z - 1095.), 1095.5],
            [9.4, 7.82, 5.95],
        ),
        3.1,
    );
    d = union(d, blob([-201.2, 27.8, 1123.], [10.3, 9.6, 7.5]), 2.8);
    d = cut(d, 1129.9 - z + 0.12 * (x + 201.) - 0.1 * (y - 29.), 2.75);
    d = cut(d, blob([-211.7, 31.04, 1105.], [2.9, 3.3, 5.9]), 1.5);
    d = cut(d, blob([-189.7, 30.3, 1103.], [3.24, 4.8, 6.5]), 1.98);

    // Triceps attachment, posterior ridge and shaft relief.
    let post = g((y - cy - b) / 5.55);
    let ridge = x - cx - 0.52 + 0.45 * sin(0.063 * z);
    let width = (0.149 * (z - 1070.) + 0.32).clamp(1.45, 8.7);
    let relief = g((z - 1108.) / 18.5) * post;
    d -= relief * (1.03 * g(ridge / width) + 1.19 * g((ridge.abs() - width) / 1.18));
    d += relief
        * (0.138 * sin(23. * ridge / width + 0.111 * z + 0.44 * sin(x + 0.37 * z))
            + 0.118 * cos(13. * ridge / width - 0.173 * z + 0.48 * sin(0.76 * y + 0.24 * z))
            + 0.08 * sin(x * 3.2 - 0.17 * z) * cos(y * 1.8 + 0.48 * z));
    d -= post * g(ridge / 1.67) * (0.72 * g((z - 1013.) / 86.) + 0.92 * g((z - 1072.) / 31.));
    d += post * 0.61 * g((ridge.abs() - 4.58) / 2.21) * g((z - 1072.) / 23.);
    d -= 0.84
        * g((y - cy + 0.28 - 0.009 * (z - 975.)) / 1.16)
        * g((x - cx + a) / 2.7)
        * g((z - 968.) / 80.);
    d += 0.075
        * (sin(1.47 * x + 0.17 * y + 0.22 * z) * cos(1.17 * y - 0.08 * z)
            + cos(0.93 * x + 0.077 * z))
        * g((z - 980.) / 100.);
    d += 0.158
        * (sin(x * 2.85 - 0.27 * z) * cos(y * 1.95 - 0.24 * z)
            + 0.79 * cos(0.96 * x + 0.35 * y + 0.38 * z))
        * g((z - 1082.) / 14.)
        * g((y - 2.2) / 5.5);

    // The final cuts preserve a smooth joint surface.
    let radius = 17.34 - 3.78 * g((x + 201.) / 4.65) - 0.92 * g((x + 210.) / 4.5);
    d = cut(
        d,
        hypot(y - 12., z - 1112.) - radius - 0.91 * g((y + z - 1124.) / 2.1),
        0.92,
    );
    cut(
        d,
        (hypot(x + 222., y - 12.) - 12.92).max((z - 1089.).abs() - 6.4),
        1.14,
    )
}
