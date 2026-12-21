use super::{
    Surface, angle, gaussian as g, loft, perlin::field, quad, ramp, section, standing,
    stations::LEFT,
};
use glam::DVec3;
use std::f64::consts::PI;

const N: usize = 112;

pub(super) fn surface() -> Surface {
    // Variable section spacing resolves the tight turns at the two ends.
    let mut heights = vec![48.065, 48.18, 48.4];
    for (start, step, count) in [(48.75, 0.45, 103), (95.0, 1.55, 191), (390.0, 0.41, 126)] {
        let increment = (start + step) - start; // floating-point arange increment
        heights.extend((0..count).map(|i| start + increment * f64::from(i)));
    }
    heights.extend([441.65, 441.85, 441.955]);
    let rings = heights.len();
    let mut points = Vec::with_capacity(rings * N + 2 * (N / 4 - 1).pow(2));
    for z in heights {
        let i = LEFT.partition_point(|p| p[0] < z) - 1;
        let t = (z - LEFT[i][0]) / (LEFT[i + 1][0] - LEFT[i][0]);
        let [_, cx, cy, rx, ry] = section(LEFT, i, t);
        for k in 0..N {
            let (s, c) = angle(k, N).sin_cos();
            points.push(DVec3::new(cx + rx * c, cy + ry * s, z));
        }
    }
    let mut triangles = loft(N, rings);
    cap(&mut points, &mut triangles, 0, true);
    cap(&mut points, &mut triangles, (rings - 1) * N, false);
    let vertices = points
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let a = if i < rings * N { angle(i % N, N) } else { 0.0 };
            standing(relief(p.to_array(), a), 24.0)
        })
        .collect();
    Surface {
        vertices,
        triangles,
    }
}

// Harmonic extension of the oriented end loop into a square grid.
// The 2D sine transform diagonalizes the interior Dirichlet Laplacian.
fn cap(points: &mut Vec<DVec3>, triangles: &mut Vec<[u32; 3]>, base: usize, reversed: bool) {
    const M: usize = N / 4;
    const K: usize = M - 1;
    let mut ids = [[0usize; M + 1]; M + 1];
    for i in 0..N {
        let (r, c) = match i / M {
            0 => (0, i),
            1 => (i - M, M),
            2 => (M, 3 * M - i),
            _ => (4 * M - i, 0),
        };
        ids[r][c] = base + if reversed { N - 1 - i } else { i };
    }
    let mut boundary = [[DVec3::ZERO; K]; K];
    for i in 0..K {
        boundary[0][i] += points[ids[0][i + 1]];
        boundary[K - 1][i] += points[ids[M][i + 1]];
        boundary[i][0] += points[ids[i + 1][0]];
        boundary[i][K - 1] += points[ids[i + 1][M]];
    }
    let omega = PI / M as f64;
    let basis: [[f64; K]; K] = std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            (omega * ((i + 1) * (j + 1)) as f64).sin() * (2.0 / M as f64).sqrt()
        })
    });
    let transform = |p: &[[DVec3; K]; K]| -> [[DVec3; K]; K] {
        std::array::from_fn(|i| {
            std::array::from_fn(|j| basis[i].iter().zip(&p[j]).map(|(w, v)| *v * *w).sum())
        })
    };
    let mut modes = transform(&transform(&boundary));
    for (i, row) in modes.iter_mut().enumerate() {
        for (j, p) in row.iter_mut().enumerate() {
            *p /= 4. - 2. * (omega * (i + 1) as f64).cos() - 2. * (omega * (j + 1) as f64).cos();
        }
    }
    let interior = transform(&transform(&modes));
    for (i, row) in interior.into_iter().enumerate() {
        for (j, p) in row.into_iter().enumerate() {
            ids[i + 1][j + 1] = points.len();
            points.push(p);
        }
    }
    for rows in ids.windows(2) {
        for j in 0..M {
            quad(
                triangles,
                [rows[0][j], rows[0][j + 1], rows[1][j + 1], rows[1][j]].map(|i| i as u32),
            );
        }
    }
}

fn zone(z: f64, lo: f64, hi: f64, taper: f64) -> f64 {
    ramp((z - lo) / taper) * ramp((hi - z) / taper)
}

fn relief([mut x, mut y, mut z]: [f64; 3], t: f64) -> [f64; 3] {
    let h = |center: f64, width| g(z - center, width);
    let a = |center: f64, width: f64| (((t - center).cos() - 1.) * 2. / (width * width)).exp();
    let edge = |center, width| a(center, width) * 0.67 + a(center, width * 0.38) * 0.33;

    // Shaft edges and the subcutaneous triangle of the anterior bifurcation.
    let u = ramp((z - 127.) / 240.);
    let ant = -0.74 - 1.02 * u + 0.055 * (z * 0.039).sin();
    let inter = -2.96 + 0.76 * u + 0.066 * (z * 0.027).cos();
    let post = 1.98 - 0.86 * u + 0.066 * (z * 0.033).sin();
    let mut d = zone(z, 75., 424., 53.)
        * (1.48 * edge(ant, 0.33) + 1.22 * edge(inter, 0.31) + 1.03 * edge(post, 0.40)
            - 0.69 * a((ant + inter) * 0.5, 0.63 - 0.42 * u)
            - 0.61 * a(0.22 - 0.57 * u, 0.73)
            - 0.42 * a(2.15, 0.59)
            - 0.54 * a(-3.13, 0.48));
    d += zone(z, 147., 416., 78.) * (1.12 * edge(2.6 + 0.28 * u, 0.32) - 0.53 * a(3.52, 0.38));
    let fork = ramp((153. - z) / 78.);
    d += zone(z, 55., 153., 24.)
        * (0.99 * edge(ant + 1.56 * fork, 0.26) + 0.83 * edge(ant - 0.48 * fork, 0.28)
            - 0.53 * a(ant + 0.42 * fork, 0.43));

    // Peroneal tendon groove, lip, ligament attachment and malleolar fossa.
    d += h(68., 17.) * (-2.14 * a(1.53, 0.275) + 1.24 * a(1.09, 0.19) + 0.68 * a(1.91, 0.17));
    d += h(63., 8.) * (-4.35 * a(2.49, 0.34) + 1.03 * edge(2.86, 0.18) + 0.72 * a(2.02, 0.18));
    d += 0.91 * h(73., 7.) * a(-1.23, 0.29) - 0.68 * h(65., 4.) * a(-1.54, 0.27)
        + 0.92 * h(55., 4.) * a(-0.82, 0.36);
    d += 0.54 * h(89., 10.) * a(3.1, 0.32) - 0.91 * h(104., 16.) * a(1.32, 0.51);

    // Biceps femoris, collateral ligament and soleus attachments at the head.
    d += h(425., 11.)
        * (1.81 * a(-0.45, 0.38) + 1.62 * a(-1.64, 0.31) - 1.12 * a(-1.05, 0.28)
            + 1.12 * a(0.91, 0.4)
            - 1.25 * a(1.73, 0.39)
            + 0.84 * a(2.17, 0.31));
    d += h(432., 6.) * (0.91 * a(-0.15, 0.31) - 1.06 * a(0.47, 0.25));
    d += h(414., 10.) * (0.88 * edge(-1.95, 0.28) + 1.11 * edge(0.79, 0.24) - 1.06 * a(0.11, 0.37));
    d -= 0.85 * h(405., 5.) * a(0.97, 0.59);
    d += 1.06 * h(439., 3.) * a(-0.34, 0.52) - 1.12 * h(436., 2.85) * a(-1.73, 0.62);

    // Anisotropic surface relief and posterior nutrient sulcus.
    let noise = |scale: f64, elongation: f64, offset: f64| {
        field(x / scale + offset, y / scale, z / elongation)
    };
    let rough = h(426., 14.) + h(67., 20.);
    d += noise(3.9, 9., 7.) * (0.41 + 0.68 * rough)
        + noise(1.3, 2.6, 2.) * (0.10 + 0.29 * rough)
        + noise(0.83, 7.2, 3.) * 0.135;
    d += rough * 0.235 * noise(0.67, 0.8, 13.);
    d -= 0.71 * h(264., 3.9) * a(2.12 + 0.018 * (z - 264.), 0.118);
    d *= zone(z, 48.45, 441.66, 2.95);
    x += t.cos() * d + 2.5 * h(427., 26.) + 0.65 * h(81., 27.);
    y += t.sin() * d + 2. * h(427., 26.);
    z -= 1.5 * h(427., 26.);

    // Tapered talar facet and the ridges around its margin.
    let k = (((y + 0.6) / (5.9 + 0.21 * (z - 64.).clamp(-8., 12.))).powi(2)
        + ((z - 67.7) / 10.).powi(2))
    .sqrt();
    let m = ramp((82. - x) / 3.) * zone(z, 51., 82., 3.);
    x += m
        * (ramp((1.19 - k) / 0.34) * (76.8 + 0.008 * (z - 68.).powi(2) - 0.062 * (y - 1.) - x)
            - 0.42 * g(k - 1.13, 0.13)
            + 0.28 * g(k - 1.29, 0.12));

    // Oblique tibial facet, styloid and posterior pocket.
    let (dx, dy, dz) = (x - 89., y - 1., z - 430.);
    let r = (((0.54 * dx + 0.4 * dy + 0.74 * dz) / 6.65).powi(2)
        + ((-0.6 * dx + 0.8 * dy) / 7.15).powi(2))
    .sqrt();
    let depth = -0.592 * dx - 0.444 * dy + 0.672 * dz;
    let q = ramp((depth + 4.) / 3.)
        * (ramp((1.31 - r) / 0.51) * (1.32 - 0.43 * r * r - depth) - 0.58 * g(r - 1.08, 0.115)
            + 0.39 * g(r - 1.27, 0.13));
    x -= 0.592 * q;
    y -= 0.444 * q;
    z += 0.672 * q;
    x += 0.37 * g(z - 427., 15.);
    z += 1.3 * ramp((z - 432.) / 9.);
    x += 1.46 * g(z - 63.8, 5.7) * g(y - 9.5, 3.3) * ramp((85. - x) / 4.);
    [x, y, z]
}
