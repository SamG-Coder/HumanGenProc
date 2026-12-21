//! Fused sacral plate, canal and foramina from PSN511/model/sacrum.py.
use crate::{
    Surface, decimate,
    field_math::{cos, exp, pchip, sin},
    isosurface, voxel,
};

const SHAPE: [usize; 3] = [208, 222, 226];
const ORIGIN: [f64; 3] = [-52., 5., 895.];
const STEP: f64 = 0.5;

fn g(x: f32) -> f32 {
    exp(-x * x)
}
fn union(a: f32, b: f32, k: f64) -> f32 {
    a.min(b) - (0.25 / k) as f32 * (k as f32 - (a - b).abs()).max(0.).powi(2)
}
fn cut(a: f32, b: f32, k: f64) -> f32 {
    -union(-a, b, k)
}
fn power(x: f32, n: f32) -> f32 {
    (x as f64).powf(n as f64) as f32
}
fn length(x: f32, y: f32, z: f32) -> f32 {
    (x * x + y * y + z * z).sqrt()
}

struct Profile {
    z: f32,
    center: f32,
    width: f32,
    depth: f32,
    canal: f32,
    wing: f32,
}

impl Profile {
    fn new(k: usize) -> Self {
        const LEVELS: [f64; 12] = [
            898., 904., 914., 924., 935., 946., 956., 967., 980., 987., 994., 1009.,
        ];
        let z = ORIGIN[2] + STEP * k as f64;
        let c = |data: &[f64]| pchip(&LEVELS, data, z) as f32;
        Self {
            z: z as f32,
            center: c(&[82., 84., 85., 84., 81., 76., 70., 61., 49., 43., 38., 35.]),
            width: c(&[10., 15., 22., 25., 30., 38., 44., 46., 46., 44., 38., 28.]),
            depth: c(&[6., 7., 8.5, 10., 11.7, 14.6, 16., 18., 21., 21., 19., 15.]),
            canal: c(&[3., 3., 4., 5., 6., 7., 8., 10., 11., 12., 13., 14.]),
            wing: g((z as f32 - 973.) / 32.),
        }
    }

    fn field(&self, x: f32, y: f32) -> f32 {
        let ax = x.abs();
        let (z, a, d, wing) = (self.z, self.width, self.depth, self.wing);
        let dy = y - self.center;
        let ell = |cx: f32, cy: f32, cz: f32, u: f32, v: f32, w: f32| {
            (length((ax - cx) / u, (y - cy) / v, (z - cz) / w) - 1.) * u.min(v).min(w)
        };

        let w = dy - 6. * (ax / a).powi(2) * wing;
        let shape = 2.55 + 0.85 * wing;
        let mut f = (power(
            power(ax / a, shape) + power((w / d).abs(), shape),
            1. / shape,
        ) - 1.)
            * d;
        f += 0.42 * cos(z * 0.35 + y * 0.087) * g((ax - a) / 6.) * (1. - wing);
        f = cut(f, z - 900., 3.);
        f = cut(
            f,
            989. - z - 3. * g((ax - 25.) / 9.) - 3. * power(ax / 47., 3.)
                + 2. * sin((y - 35.) * 0.13),
            3.,
        );

        // Body remnants and transverse ridges on the pelvic face.
        for (zc, rx, rz) in [
            (982., 25., 18.),
            (961., 20., 14.),
            (941., 17., 13.),
            (923., 14., 11.),
            (907., 10., 9.),
        ] {
            let q = (length(ax / rx, (dy + 0.34 * d) / (d * 0.94), (z - zc) / rz) - 1.) * 10.;
            f = union(f, q, 3.);
        }
        f = union(f, ell(0., 32., 987., 24., 17., 11.), 2.4);
        f = cut(f, 993. - z - 0.75 * g(ax / 18.) * g((y - 33.) / 11.), 1.9);
        let offset = sin(x * 0.25);
        for (zc, xp) in [(971., 22.), (951., 19.), (933., 16.), (916., 11.)] {
            let dz = z - zc + 2.6 * (ax / xp).powi(2) - 0.45 * offset;
            let ridge = ((dz / 1.65).powi(2)
                + ((dy + d * 1.08 - 1.3 * (ax / xp).powi(2)) / 2.45).powi(2)
                + power(ax / (xp + 2.), 6.))
            .sqrt();
            f = union(f, (ridge - 1.) * 1.7, 1.6);
        }

        // Auricular surfaces, ligamentous grooves and tuberosities.
        f = union(f, ell(34., 60., 971., 13.7, 19., 20.), 4.);
        f = union(f, ell(37., 54., 977., 10., 18., 9.), 3.);
        f = union(f, ell(34., 68., 956., 11., 14., 14.), 3.);
        let outer =
            45.4 - 0.46 * sin(y * 0.26 + z * 0.18) - 1.1 * g((y - 59. + (z - 966.) * 0.37) / 4.);
        f = cut(f, outer - ax, 2.5);
        let cres = y - 52. + 0.44 * (z - 967.) - 0.015 * (z - 967.).powi(2);
        let band = (((ax - 45.7) / 1.4).powi(2)
            + ((cres - 9.) / 2.8).powi(2)
            + power((z - 968.) / 17., 4.))
        .sqrt();
        f = cut(f, (band - 1.) * 1.75, 1.5);
        f = cut(f, ell(40.5, 76., 975., 4., 5., 7.), 2.);
        f = union(f, ell(33., 76., 977., 4.3, 6., 6.), 3.);
        f = union(f, ell(29., 81., 967., 4., 7., 5.), 2.4);
        f = union(f, ell(31., 83., 958., 4., 6., 4.), 3.);
        f = cut(f, ell(32., 35., 950., 6., 18., 10.), 2.);
        f = cut(f, ell(32., 35., 969., 6., 5., 7.), 3.);
        f = union(f, ell(40., 44., 978., 4.5, 10., 7.), 2.5);

        // Laminae, posterior crests, superior facets and cornua.
        for (j, (zc, pos)) in [(982., 32.), (961., 31.), (942., 26.), (926., 19.)]
            .into_iter()
            .enumerate()
        {
            let j = j as f32;
            let dz = z - zc;
            f = union(
                f,
                (length(
                    x / (5. - j * 0.5),
                    (dz + dy * 0.32 - 7.) / 8.,
                    (dy - d - 2.) / (9. - j),
                ) - 1.)
                    * 4.,
                3.7,
            );
            f = union(
                f,
                (length(
                    (ax - (13. - j * 2.)) / 4.,
                    (dz - 0.24 * (ax - 14.)) / 7.,
                    (dy - d) / 6.,
                ) - 1.)
                    * 4.,
                2.,
            );
            f = union(
                f,
                (length(
                    (ax - pos) / 5.,
                    (dz - 0.42 * (ax - pos)) / 7.,
                    (dy - d + 2.) / 6.5,
                ) - 1.)
                    * 4.,
                2.,
            );
            f = union(
                f,
                (length((ax - 11.) / 12., (dz + 0.42 * ax) / 5., (dy - d + 1.) / 4.) - 1.) * 4.,
                2.,
            );
            f = cut(
                f,
                (length((ax - 7. + j * 0.75) / 3., (dy - d - 3.6) / 4.4, dz / 14.) - 1.) * 3.,
                2.,
            );
        }
        f = union(f, ell(20., 62., 990., 6.7, 8., 13.4), 3.);
        f = union(f, ell(21., 62., 996., 6., 7.6, 7.6), 2.);
        f = cut(f, (ax - 15.3).max(994. - z), 1.3);
        f = union(f, ell(8.5, 91., 906., 3., 3., 6.3), 2.);

        // Canal with four paired foramina and flared nerve sulci.
        let q = self.canal;
        let ry = dy - 0.46 * d;
        let canal = ((ax / (q * (1. - 0.6 * ry / q).clamp(0.5, 1.3))).powi(2)
            + (ry / (q * 0.52 + 1.)).powi(2))
        .sqrt();
        let mut void = (canal - 1.) * q * 0.60;
        void = union(
            void,
            (((ax / 5.5).powi(2) + ((z - 902.) / 14.5).powi(2)).sqrt() - 1.) * 6.
                + (0.5 - dy).max(0.),
            2.2,
        );
        let t = ((dy + d) / d / 1.65).clamp(0., 1.);
        let flare = (-dy / d - 0.4).max(0.);
        let back = (dy / d - 0.60).max(0.);
        for (j, (zc, xp)) in [(970., 22.), (950., 19.), (933., 16.), (915., 11.5)]
            .into_iter()
            .enumerate()
        {
            let dz = z - zc;
            let dx = ax - xp;
            let radius = (4.9 - j as f64 * 0.55) as f32 - 1.9 * t + 0.85 * back + 1.1 * flare;
            let mut u = dx + 1.8 * t - 1.6 * flare + 0.44 * offset;
            u += 0.82 * sin(dz * 0.46 + (j as f64 * 0.9) as f32) * (flare + 0.37).clamp(0., 1.);
            let axial = dy + d - 0.1 * dx;
            let sulcus = (length(
                (dx - 4.2) / 8.7,
                (axial + 0.65) / 2.65,
                (dz + 2. + 0.36 * dx) / 3.7,
            ) - 1.)
                * 2.45;
            f = cut(f, sulcus, 2.7);
            let v = dz - 1.85 * t + 0.28 * u + 0.45 * sin(0.19 * x + 0.12 * y);
            let through = ((u / (1. + 0.65 * flare + 0.08 * t)).powi(2)
                + (v / (1.03 - 0.19 * flare)).powi(2))
            .sqrt()
                - radius;
            let through = union(
                through,
                ((u + back * 1.6).powi(2) + (v - back * 1.3).powi(2)).sqrt() - radius * 0.84,
                1.25,
            );
            let branch =
                length(dy - 0.4 * d, dz - 1.6, (dx + 2.).max(0.)) - (3.25 - j as f64 * 0.37) as f32;
            void = union(void, union(through, branch, 2.), 1.4);
        }
        void = cut(void, (y - 85.65 + 0.36 * (z - 900.)).max(z - 907.), 1.6);
        f = cut(f, void, 2.15);
        let plate = (length(ax / 9.8, (y - 80.6) / 4.6, (z - 902.9) / 4.2) - 1.) * 4.;
        f = union(f, plate, 1.5);

        // Spatially varying surface texture and traction furrows.
        f += 0.085 * sin(0.55 * x + 0.43 * y) * cos(0.69 * z)
            + 0.06 * sin(0.94 * x - y * 0.56 + 0.39 * z);
        f += 0.21
            * (0.35 + 0.65 * g((dy - d) / 9.))
            * sin(x * 0.45 + y * 0.38)
            * cos(y * 0.65 + z * 0.4);
        let local = g((dy + d) / 6.) * g((ax - 8.) / 9.) * g((z - 952.) / 31.);
        f += local * (0.25 * cos(0.97 * ax - 0.15 * z) + 0.11 * sin(1.55 * x + 0.21 * z));
        f += 0.27
            * g((dy - d) / 7.)
            * g((ax - 14.) / 16.)
            * g((z - 954.) / 32.)
            * sin(1.19 * ax + 0.38 * z)
            * sin(0.6 * z - 0.48 * dy);
        cut(f, z - 900.15, 1.05)
    }
}

// Follow the outer surface and the canal through adjacent crossing
// cells. Sorting the result restores the original contouring order.
pub(super) fn contour() -> Surface {
    let [nx, ny, nz] = SHAPE;
    let sx = ny * nz;
    let profiles: Vec<_> = (0..nz).map(Profile::new).collect();
    let mut grid = vec![f32::NAN; nx * sx];
    let mut seen = vec![false; grid.len()];
    let mut mixed = Vec::new();
    let center = (nx / 2 * ny + ny / 2) * nz;
    let mut todo: Vec<_> = (center..center + nz - 1).collect();
    let offsets = [0, 1, nz, nz + 1, sx, sx + 1, sx + nz, sx + nz + 1];
    let xyz = |id: usize| [id / sx, id % sx / nz, id % nz];
    while let Some(id) = todo.pop() {
        if seen[id] {
            continue;
        }
        seen[id] = true;
        let mut inside = false;
        let mut outside = false;
        for k in offsets {
            let p = id + k;
            if grid[p].is_nan() {
                let [i, j, z] = xyz(p);
                grid[p] = profiles[z].field(-52. + 0.5 * i as f32, 5. + 0.5 * j as f32);
            }
            inside |= grid[p] <= 0.;
            outside |= grid[p] > 0.;
        }
        if inside && outside {
            mixed.push(id);
            for step in [sx, nz, 1] {
                todo.push(id - step);
                todo.push(id + step);
            }
        }
    }
    drop(seen);
    mixed.sort_unstable();
    isosurface::marching_cubes_active(
        SHAPE,
        ORIGIN,
        STEP,
        mixed
            .into_iter()
            .map(|id| (xyz(id), offsets.map(|d| grid[id + d]))),
    )
}

pub(super) fn build() -> Surface {
    let mut mesh = contour();
    let edges = voxel::edges(&mesh.triangles);
    voxel::smooth(&mut mesh.vertices, &edges, 0.63, 4);
    let ratio = (78_000. / mesh.triangles.len() as f64) as f32;
    decimate::collapse_with_edges(mesh, edges, ratio).0
}
