use super::{Surface, band, cut, ellipsoid, g, profile, square, union};
use crate::field_math::{atan2, cos, exp, hypot, sin};

const SHAPE: [usize; 3] = [180, 209, 850];
const ORIGIN: [f32; 3] = [181., -25., 843.];
const STEP: f32 = 0.345;

pub(super) fn build() -> Surface {
    // LU used a single-precision arange, whose stride is the difference
    // between its first two rounded coordinates on each axis.
    let [xs, ys, zs] = std::array::from_fn(|axis| {
        let start = ORIGIN[axis];
        let stride = (start + STEP) - start;
        (0..SHAPE[axis])
            .map(|i| start + i as f32 * stride)
            .collect::<Vec<_>>()
    });
    let rows: Vec<_> = zs.iter().copied().map(profile::left).collect();
    let mut mesh = band::marching_cubes_with(SHAPE, [0.; 3], 1., |[i, j, k]| {
        field([xs[i], ys[j], zs[k]], rows[k])
    });
    for p in &mut mesh.vertices {
        *p = std::array::from_fn(|i| p[i] * STEP + ORIGIN[i]);
    }
    mesh
}

fn field(point: [f32; 3], [cx, cy, rx, ry, amp]: [f32; 5]) -> f32 {
    let [x, y, z] = point;
    let blob = |centre, radii| ellipsoid(point, centre, radii);
    let (u, v) = ((x - cx) / rx, (y - cy) / ry);
    let angle = atan2(v, u) + 0.18 - 0.003 * (z - 945.);
    let mut d = (hypot(u, v) - 1. - amp * (cos(3. * angle) + 0.22 * cos(6. * angle))) * rx;
    d = cut(d, z - 853.9, 2.);
    d = cut(d, 1128.6 - z - 0.056 * (x - 201.) - 0.11 * (y - 29.), 4.1);

    // Distal articular dome, styloid, foveal recess and tendon channel.
    d = union(d, blob([228.6, -10.5, 858.], [7.35, 7.4, 4.7]), 1.5);
    d = union(
        d,
        blob([222.1 + 0.135 * (z - 852.), -5.9, 857.2], [2.9, 3.2, 8.3]),
        2.,
    );
    d = cut(d, blob([225.5, -8., 852.2], [2.4, 3.3, 3.1]), 1.1);
    d = cut(d, blob([224.4, -1., 862.], [2.5, 3.2, 14.]), 1.25);

    // Coronoid tip, brachialis tuberosity, sublime tubercle and supinator ridge.
    d = union(
        d,
        blob(
            [199.9, 1.65 - 0.56 * (z - 1095.), 1095.7],
            [9.8, 7.84, 5.05],
        ),
        3.5,
    );
    d = union(
        d,
        blob(
            [199.3 + 0.09 * (1078. - z), 3.6 + 0.39 * (1078. - z), 1077.],
            [4.2, 4., 16.1],
        ),
        2.4,
    );
    d = union(d, blob([191., 6.5, 1089.], [3.65, 5.15, 6.]), 2.5);
    d = union(
        d,
        blob(
            [209.8 - 0.06 * (z - 1071.), 19. + 0.24 * (z - 1071.), 1070.],
            [2.44, 3.22, 23.],
        ),
        2.8,
    );
    d = cut(d, blob([212., 13., 1067.], [4., 6., 18.]), 1.9);

    // Radial notch and trochlear sulcus. The second cut separates the facets.
    d = cut(
        d,
        (hypot(x - 222., y - 11.) - 13.5).max((z - 1089.).abs() - 6.),
        1.12,
    );
    let radius = 17.8 - 3.85 * g((x - 201.) / 4.7) - 1.3 * g((x - 210.) / 4.5);
    let r = hypot(y - 12., z - 1112.);
    d = cut(d, r - radius, 1.1);
    d = cut(d, r - radius - 1.08 * g((y + z - 1124.) / 2.2), 0.5);
    d = cut(d, blob([201., 21.3, 1125.4], [5.4, 1.3, 4.]), 0.65);
    d = cut(d, blob([211., 32., 1105.], [2.4, 3.5, 4.8]), 1.5);
    d = cut(d, blob([190., 31., 1105.], [3.75, 5.4, 6.]), 1.75);
    d = cut(d, blob([201., 43.3, 1118.], [9., 3.8, 8.]), 2.25);

    // Posterior relief and triceps attachment.
    d -= 0.46
        * exp(-square((x - cx + 2.) / 2.4)
            - square((y - cy - ry) / 3.)
            - square((z - 1024.) / 66.));
    let ridge = x - cx + 0.85;
    let width = (0.163 * (z - 1073.) + 1.).clamp(1.6, 9.);
    let post = g((y - cy - ry) / 6.);
    let fan = g((z - 1107.) / 19.) * post;
    d -= fan * (1.04 * g(ridge / width) + 0.68 * g((ridge.abs() - width) / 1.55));
    d += fan
        * (0.115 * sin(20. * ridge / width + 0.19 * z + 0.56 * sin(0.73 * x + 0.39 * y))
            + 0.085 * sin(9. * ridge / width - 0.29 * z + 0.32 * cos(x)));
    d -= 1.32 * g(ridge / 1.86) * g((z - 1069.) / 41.) * post;
    d += 0.63 * g((ridge.abs() - 5.1) / 2.3) * g((z - 1080.) / 21.) * post;

    // Anterior insertion and depressions.
    let front = g((z - 1082.) / 16.) * g((y - 2. + 0.4 * (z - 1076.)) / 5.4);
    let fork = ((z - 1063.) * 0.225).clamp(1., 7.);
    d -= front * (1.19 * g((ridge.abs() - fork) / 1.18) + 0.12 * sin(x * 3.7 + z * 0.15));
    d += 0.48 * g((x - 195.2) / 2.2) * g((z - 1072.) / 11.) * g((y - 9.) / 5.);
    d -= 0.48 * g((z - 1095.6) / 1.55) * g((y + 4.4) / 4.4) * g((x - 200.) / 9.8);

    // Interosseous crest, pronator attachment and styloid buttress.
    d -= 0.92
        * g((y - cy + 1.05 - 0.014 * (z - 970.)) / 1.12)
        * g((x - cx - rx) / 2.9)
        * g((z - 967.) / 77.);
    d -= 0.62 * g((x - cx + 3.3) / 1.08) * g((y - cy + ry) / 2.35) * g((z - 893.) / 20.);
    d += 0.59 * g((x - cx + 0.27) / 2.4) * g((y - cy + ry) / 2.8) * g((z - 891.) / 18.);
    d -= 0.68 * g((x - cx + 4.5) / 1.6) * g((y - cy - 5.) / 3.) * g((z - 871.) / 14.);
    d += 0.55 * g((x - cx + 1.6) / 1.35) * g((y - cy - 7.) / 2.4) * g((z - 864.) / 9.);
    d -= 0.31 * g((z - 858.2) / 1.6) * g((y + 16.) / 4.2);
    let taper = f64::from((z - 989.) / 94.).powi(4) as f32;
    d += 0.066
        * (sin(1.54 * x + 0.081 * z) * sin(0.86 * y + 0.106 * z) + cos(1.33 * y - 0.09 * z))
        * exp(-taper);
    d
}
