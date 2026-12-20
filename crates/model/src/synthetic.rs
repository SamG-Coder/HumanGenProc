//! Original mathematical test surface. No scanned vertices or biological claims.
use crate::{Patch, Strand};

fn draw(seed: &mut u32) -> f32 {
    // xorshift32, high 24 bits are exactly representable on both hosts.
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed >> 8) as f32 / 16_777_216.
}

impl Patch {
    pub fn synthetic() -> Self {
        const NX: u32 = 48;
        const NY: u32 = 27;
        let mut vertices = Vec::new();
        let mut triangles = Vec::new();
        for j in 0..=NY {
            let v = 2. * j as f32 / NY as f32 - 1.;
            for i in 0..=NX {
                let u = 2. * i as f32 / NX as f32 - 1.;
                let asym = u - 0.035 * v;
                vertices.push([
                    0.048 * u,
                    1.5 + 0.027 * v + 0.007 * u * u,
                    0.1 - 0.021 * asym * asym - 0.011 * v * v,
                ]);
                if i < NX && j < NY {
                    let a = j * (NX + 1) + i;
                    let b = a + NX + 1;
                    triangles.extend([[a, a + 1, b], [a + 1, b + 1, b]]);
                }
            }
        }
        let mut strands = Vec::with_capacity(2636);
        let mut seed = 0x64be_492d;
        // Jittered strata across the jaw, with additional density in the centre.
        for id in 0..2636 {
            let cell = if id < NX * NY * 2 {
                id / 2
            } else {
                (4 + id % 19) * NX + 16 + id % 16
            };
            let triangle = cell * 2 + u32::from(draw(&mut seed) < 0.5);
            let [a, b, c] = triangles[triangle as usize].map(|i| vertices[i as usize]);
            let (mut r, mut s) = (draw(&mut seed), draw(&mut seed));
            if r + s > 1. {
                r = 1. - r;
                s = 1. - s;
            }
            let w = 1. - r - s;
            let [x, y, z] = std::array::from_fn(|k| w * a[k] + r * b[k] + s * c[k]);
            let u = x / 0.048;
            let v = (y - 1.5) / 0.027;
            let length = 0.005 + 0.009 * draw(&mut seed) + 0.003 * (1. - u * u);
            let sweep = 0.30 * u + 0.06 + 0.32 * (draw(&mut seed) - 0.5);
            let curl = (draw(&mut seed) - 0.5) * 0.24;
            let points = (0..7)
                .map(|i| {
                    let t = i as f32 / 6.;
                    let d = t * length;
                    [
                        x + d * (sweep + curl * t),
                        y - d * (0.56 + 0.25 * t - 0.13 * v),
                        z + d * (0.76 + 0.22 * v - 0.36 * t + curl * t),
                    ]
                })
                .collect();
            strands.push(Strand {
                id,
                triangle,
                weights: [w, r, s],
                points,
            });
        }
        Self {
            vertices,
            triangles,
            strands,
        }
    }
}
