use super::{Surface, angle, gaussian as g, loft, ramp, section, standing, stations::RIGHT};

const N: usize = 88;

pub(super) fn surface() -> Surface {
    let mut vertices = Vec::with_capacity(421 * N + 2);
    for (i, pair) in RIGHT.windows(2).enumerate() {
        let z = pair[0][0];
        let spacing = if (105.0..=390.0).contains(&z) {
            1.42
        } else {
            0.54
        };
        let steps = (((pair[1][0] - z) / spacing).ceil() as usize).max(3);
        // Both poles are inserted separately, after all the rings.
        for j in usize::from(i == 0)..steps {
            let row = section(RIGHT, i, j as f64 / steps as f64);
            for k in 0..N {
                vertices.push(standing(point(row, angle(k, N)), -24.0));
            }
        }
    }
    let last = vertices.len() as u32;
    let mut triangles = loft(N, vertices.len() / N);
    let upper = last - N as u32;
    vertices.push(standing([-85., 4., 48.], -24.));
    vertices.push(standing([-101., 12., 442.4], -24.));
    for j in 0..N as u32 {
        let next = (j + 1) % N as u32;
        triangles.extend([[last, next, j], [upper + j, upper + next, last + 1]]);
    }
    Surface {
        vertices,
        triangles,
    }
}

fn point([z, u, v, r, h]: [f64; 5], a: f64) -> [f64; 3] {
    let (s, c) = a.sin_cos();
    let l = |b: f64, w| g(2. * ((a - b) * 0.5).sin(), w);
    let mid = ramp((z - 83.) / 56.) * ramp((421. - z) / 60.);
    let twist = 0.56 * ((z - 219.) / 77.).tanh() + 0.08 * (z * 0.026).sin();

    // The three shaft margins twist at different rates.
    let mut f = 1.
        + mid
            * (0.171 * l(-1.82 + twist, 0.21)
                + 0.246 * l(-0.25 + 0.6 * twist, 0.19)
                + 0.177 * l(1.96 + twist, 0.28)
                - 0.088 * l(-0.95, 0.46)
                - 0.095 * l(0.37, 0.4)
                + 0.145
                    * l(0.79 + 0.35 * ((z - 232.) / 60.).tanh(), 0.18)
                    * ramp((z - 130.) / 85.)
                - 0.11 * l(2.91 + twist, 0.59));
    f += g(z - 122., 38.) * (0.085 * l(-2.33, 0.22) + 0.077 * l(2.85, 0.25));
    f += g(z - 427., 9.) * (0.095 * l(-2.64, 0.34) + 0.067 * l(-1.28, 0.39) - 0.062 * l(2.35, 0.4));
    f += g(z - 71., 15.) * (0.061 * l(2.08, 0.21) + 0.053 * l(-1.44, 0.31));
    f += 0.009
        * ((8. * a + 0.17 * z).sin()
            + 0.6 * (13. * a - 0.09 * z).sin()
            + 0.35 * (18. * a + 0.73 * z).sin());

    // Oblique bifurcation of the anterior border and peroneal attachment.
    f += 0.098 * l(-2.8 + 0.013 * (z - 90.), 0.15) * g(z - 102., 30.);
    f += 0.072 * l(2.6 + 0.012 * (z - 97.), 0.16) * g(z - 108., 29.);
    f += 0.055 * g(z - 345., 52.) * l(2.88 + 0.006 * (z - 345.), 0.20);
    f -= 0.043 * g(z - 235., 10.) * l(0.56 + 0.008 * (z - 235.), 0.12);

    // Neck, soleal line and insertion of biceps femoris.
    f += 0.095 * g(z - 420., 12.) * l(-2.91 + 0.035 * (z - 423.), 0.22);
    f += 0.068 * g(z - 412., 16.) * l(1.89 + 0.022 * (z - 415.), 0.17);
    f -= 0.074 * g(z - 427., 5.) * l(-2.15, 0.33);
    f += 0.041 * g(z - 430., 7.) * l(-1.65, 0.18);
    f += 0.063 * g(z - 432., 7.) * l(2.87, 0.2);
    let local = g(z - 426., 13.) + g(z - 70., 14.);
    f += local
        * (0.011 * (11. * a - 0.4 * z).cos()
            + 0.005 * (19. * a + 0.93 * z).sin()
            + 0.005 * (23. * a + 0.31 * z).sin());
    let mut x = -u + r * c * f;
    let mut y = v + h * s * f;

    // Posterior tendon sulcus, talar facet and malleolar fossa.
    y -= 2.7 * l(1.58 + 0.007 * (z - 76.), 0.34) * g(z - 77., 20.);
    let face = ramp((z - 51.) / 10.)
        * ramp((81. - z) / 6.)
        * ramp((c - 0.48) / 0.38)
        * ramp((6. - y) / 5.);
    x += (-76.8 - 0.15 * (72. - z) - 0.055 * (y + 2.) - x) * face;
    x -= 3.85 * g(z - 66., 7.2) * l(0.57, 0.31);
    x += 0.42 * g(z - 75., 5.) * l(0.51, 0.33);
    x += 0.46 * g(z - 67., 7.) * l(0.95, 0.17);
    x -= 0.49 * g(z - 63., 6.) * l(-2.9, 0.48);

    // Oblique articulation at the tibia.
    let plane = -85.05 - 0.89 * (z - 429.) + 0.19 * (y - 1.);
    x += (plane - x)
        * ramp((z - 422.) / 6.)
        * ramp((438. - z) / 4.)
        * ramp((c - 0.37) / 0.44)
        * ramp((10. - (y - 1.).abs()) / 5.);
    [x + 1.65 * g(z - 86., 11.) * l(0.15, 0.85), y, z]
}
