//! Regional relief in millimetres. LF adds seeded striations to the
//! simplified polygons. RF sculpts the smooth net before simplification.

use super::{g, gaussian, right::separation, smooth};
use crate::{
    Surface,
    field_math::{cos, sin},
    sampling::Rng,
    voxel,
};
use glam::{DVec3, Vec3};

pub(super) fn left(surface: &mut Surface, ids: &[u32]) {
    // Recover the original face loops for angle-weighted normals. A
    // rejoined quad must contribute once to each corner.
    let mut faces = Vec::with_capacity(surface.triangles.len());
    let mut i = 0;
    while i < ids.len() {
        let [a, b, c] = surface.triangles[i];
        if ids.get(i + 1) == Some(&ids[i]) {
            let [d, e, f] = surface.triangles[i + 1];
            faces.push(if a == d { [a, b, c, f] } else { [a, b, e, c] });
            i += 2;
        } else {
            faces.push([a, b, c, u32::MAX]);
            i += 1;
        }
    }
    let normals = voxel::normals(
        &surface.vertices,
        faces
            .iter()
            .map(|p| if p[3] == u32::MAX { &p[..3] } else { &p[..] }),
    );
    let mut rng = Rng::seed(511);
    // Use the source's phase range of 6.28 radians.
    #[allow(clippy::approx_constant)]
    let waves: [[([f64; 3], f64); 9]; 3] = std::array::from_fn(|_| {
        std::array::from_fn(|_| {
            (
                [rng.normal(), rng.normal(), rng.normal()],
                6.28 * rng.random(),
            )
        })
    });
    for (point, n) in surface.vertices.iter_mut().zip(normals) {
        let p = Vec3::from(*point).as_dvec3();
        let [x, y, z] = p.to_array();
        let n = n.as_dvec3();
        let grain = |band: usize, sx: f64, sy: f64, sz: f64| {
            waves[band]
                .iter()
                .map(|&([u, v, w], phase)| (u * x / sx + v * y / sy + w * z / sz + phase).sin())
                .sum::<f64>()
                / 4.5_f64.sqrt()
        };
        let end = gaussian((z - 490.) / 14.) * n.x.powi(2);
        let greater = ((x - 115.) / 19.).clamp(0., 1.) * gaussian((z - 884.) / 32.);
        let post = n.y.max(0.) * gaussian((z - 671.) / 194.);
        let crest = gaussian((x - (132. + 0.775 * (z - 873.))) / 8.)
            * gaussian((y + 10.) / 13.)
            * gaussian((z - 876.) / 27.);
        let mut h = (0.122 * end + 0.125 * greater + 0.094 * post + 0.127 * crest)
            * grain(0, 1.55, 1.38, 3.8);
        h += (0.034 + 0.088 * end + 0.123 * greater + 0.05 * post) * grain(1, 0.88, 1.1, 1.8);
        h += 0.052 * grain(2, 2.4, 2.6, 10.);
        let head = p.distance(DVec3::new(88., 0., 907.));
        h *= ((head - 24.) / 8.).clamp(0., 1.)
            * ((z - 467.) / 21. + 0.45 * n.x.max(0.)).clamp(0., 1.);
        *point = (p + n * h).as_vec3().to_array();
    }
}

fn ramp(v: f64) -> f64 {
    let t = v.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn height([x, y, z]: [f32; 3], nx: f32, ny: f32) -> f64 {
    let spot = |[cx, cy, cz]: [f32; 3], [rx, ry, rz]: [f32; 3]| {
        g((x - cx) / rx) * g((y - cy) / ry) * g((z - cz) / rz)
    };
    let line = |rows: &[[f64; 2]], amp: f64, width: f64, gate: f32| {
        let z = f64::from(z);
        let n = rows.len();
        if z <= rows[0][0] || z >= rows[n - 1][0] {
            return 0.;
        }
        let k = rows.partition_point(|r| r[0] < z);
        let [a, b] = rows[k - 1];
        let [c, d] = rows[k];
        let center = b + (d - b) / (c - a) * (z - a);
        let fade = ramp((z - rows[0][0]) / (rows[1][0] - rows[0][0]))
            * ramp((rows[n - 1][0] - z) / (rows[n - 1][0] - rows[n - 2][0]));
        amp * fade * gaussian((f64::from(x) - center) / width) * f64::from(gate)
    };
    let back = smooth((ny + 0.15) / 0.65);
    let front = smooth((0.15 - ny) / 0.8);

    // Intertrochanteric line, posterior crest and pectineal line.
    let mut h = line(
        &[
            [836., 118.],
            [850., 123.],
            [860., 132.],
            [872., 140.],
            [888., 147.],
            [899., 152.],
        ],
        2.9,
        3.6,
        front,
    );
    h -= line(
        &[[848., 126.], [855., 123.], [876., 135.], [890., 141.]],
        1.25,
        5.,
        front,
    );
    h += line(
        &[
            [836., 113.],
            [849., 118.],
            [861., 132.],
            [872., 139.],
            [886., 143.],
            [901., 146.],
        ],
        3.05,
        4.4,
        back,
    );
    h += f64::from(
        1.2 * spot([138., 27., 873.], [6., 9., 6.]) + 2.35 * spot([115., 25., 851.], [8., 8., 6.]),
    );
    h -= f64::from(1.75 * spot([128., 20., 889.], [8., 13., 8.]));
    h += line(
        &[[745., 110.], [795., 116.], [824., 120.], [852., 119.]],
        1.2,
        2.5,
        back,
    );

    // Facets of the greater trochanter.
    let outer = smooth((nx + 0.2) / 0.9);
    h += f64::from(
        outer
            * (-3.1 * g((z - 881. + 0.38 * (y - 5.)) / 11.) * g((y - 9.) / 10.)
                + 1.6 * g((z - 892. + 0.42 * (y - 8.)) / 3.) * g((y - 10.) / 13.)
                + 1.45 * g((z - 865. - 0.38 * y) / 4.5) * g((y - 4.) / 14.)),
    );
    h += f64::from(1.6 * spot([146., 18., 899.], [9., 12., 6.]));
    h += line(
        &[
            [751., 118.],
            [791., 130.],
            [819., 138.],
            [844., 148.],
            [881., 154.],
        ],
        1.65,
        3.4,
        back,
    );
    h -= line(
        &[[765., 119.], [804., 129.], [837., 138.], [868., 149.]],
        1.,
        5.8,
        back,
    );

    // Neck margin and paired linea aspera.
    let along = 0.8 * (x - 88.) + 0.14 * y - 0.58 * (z - 907.);
    h += f64::from(
        g((along - 13. - 0.04 * y) / 3.15)
            * 0.68
            * smooth((124. - x) / 20.)
            * smooth((z - 871.) / 15.),
    );
    h -= f64::from(
        g((along - 19.) / 3.65) * 0.43 * smooth((124. - x) / 20.) * smooth((z - 871.) / 15.),
    );
    let cx = 59. + 79. * ((z - 490.) / 375.).clamp(0., 1.);
    let sep = separation(z);
    let a = x - cx - 0.35 * sin(0.082 * z);
    h += f64::from(
        (0.92 * g((a - sep) / 1.85) + 0.73 * g((a + sep) / 1.7) - 0.62 * g(a / 2.6))
            * back
            * smooth((z - 500.) / 35.)
            * smooth((854. - z) / 65.),
    );
    let rear = smooth((ny + 0.36) / 0.92);
    h += line(
        &[
            [485., 22.],
            [500., 27.],
            [517., 35.],
            [540., 48.],
            [580., 67.],
        ],
        1.8,
        3.,
        rear,
    );
    h += line(
        &[
            [485., 92.],
            [500., 89.],
            [517., 85.],
            [540., 84.],
            [580., 81.],
        ],
        1.65,
        2.5,
        rear,
    );
    h -= f64::from(1.45 * spot([58., 11., 511.], [16., 12., 17.]));

    // Articular arcs to epicondylar surfaces.
    h += f64::from(
        1.9 * spot([25., 7., 503.], [5., 7., 5.]) + 1.4 * spot([94., -8., 493.], [5., 7., 5.]),
    );
    h -= f64::from(
        1.32 * spot([18., 2., 483.], [8., 9., 4.]) + 1.28 * spot([91., 12., 489.], [7., 8., 4.]),
    );
    h += f64::from(back * (1.35 * g((z - 494. + 0.2 * (x - 58.)) / 2.4) * g((x - 54.) / 15.)));
    h += f64::from(
        front
            * (1.25 * g((z - 507. + 0.017 * (x - 60.).powi(2)) / 2.9) * g((x - 58.) / 25.)
                - 0.86 * g((z - 513. + 0.017 * (x - 60.).powi(2)) / 3.2) * g((x - 58.) / 21.)),
    );

    // Striae follow the attachment tracks.
    let mut tracks = sin(a * 2.2 + 0.13 * z + 0.68 * sin(z * 0.33)) * cos(0.45 * y + 0.05 * z);
    tracks += 0.57 * sin(1.25 * y - 0.72 * a + 0.11 * z) * cos(0.71 * x + 0.2 * z);
    let zone = smooth((z - 482.) / 18.) * smooth((908. - z) / 22.) * smooth((along - 17.) / 10.);
    let texture =
        zone * (0.12 * tracks + 0.066 * sin(z * 2.07 + x * 0.8) * cos(2.13 * y + z * 0.2));
    h + f64::from(texture) * (h.abs() + f64::from(0.4 * back)).clamp(0., 1.45)
}

pub(super) fn right(points: &mut [[f32; 3]], quads: &[[u32; 4]]) {
    let normals = voxel::normals(points, quads.iter().map(|q| q.as_slice()));
    for (p, n) in points.iter_mut().zip(normals) {
        let [x, y, z] = *p;
        let h = height([-x, y, z], -n.x, n.y);
        *p = (Vec3::from(*p).as_dvec3() + n.as_dvec3() * h)
            .as_vec3()
            .to_array();
    }
}
