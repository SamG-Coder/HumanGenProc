//! Style the existing guide banks in renderer coordinates (metres, Y up).
//! Styled follicles come from the current skin. The longer shafts are
//! procedural design choices beyond the original short groom.
#[cfg(any(test, target_arch = "wasm32", feature = "native-exterior"))]
pub mod roots;
use super::Groom;
fn fade(x: f32, lo: f32, hi: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
use human_life::hair::REGIONS;

pub const BANKS: [&str; 3] = ["Cheeks", "Jaw and chin", "Upper lip"];

#[derive(Default, PartialEq, Clone, Copy)]
pub struct Style {
    density: u8,
    thickness: u8,
    shape: u8,
    grain: u8,
    pattern: u8,
    beard: Option<usize>,
}
impl Style {
    pub fn body(g: &Groom, i: usize) -> Self {
        Self {
            density: g.density[i],
            thickness: g.thickness[i],
            shape: if REGIONS[i].name.starts_with("Brow ") {
                g.brow_style
            } else {
                0
            },
            grain: 0,
            pattern: 0,
            beard: None,
        }
    }
    pub fn beard(g: &Groom, i: usize) -> Self {
        Self {
            density: g.beard_density[i],
            thickness: 100,
            shape: g.beard_style,
            grain: g.grain,
            pattern: g.pattern,
            beard: Some(i),
        }
    }
    pub fn apply(self, points: usize, positions: &mut [[f32; 3]], radii: &mut [f32], mm: f64) {
        if self.density == 100 && self.thickness == 100 && self.shape == 0 {
            return;
        }
        for (i, (curve, widths)) in positions
            .chunks_exact_mut(points)
            .zip(radii.chunks_exact_mut(points))
            .enumerate()
        {
            let root = curve[0];
            let fraction = if self.shape != 0 && self.beard.is_some() {
                growth(self.pattern, root)
            } else {
                1.
            };
            if noise(i, 0) >= f32::from(self.density) * 0.01 * fraction {
                curve.fill(root);
                continue;
            }
            let mut thickness = f32::from(self.thickness) * 0.01;
            if self.shape != 0 {
                thickness *= match self.beard {
                    Some(bank) => grow(curve, i, bank, self.shape, self.grain, mm.min(65.) as f32),
                    None => comb(curve, self.shape),
                };
            }
            for r in widths {
                *r = (*r * thickness).min(0.00025);
            }
        }
    }
}

// Fixed by follicle, so decreasing density always retains a subset, including during motion.
fn noise(i: usize, key: u32) -> f32 {
    let mut x = (i as u32) ^ key.wrapping_mul(0x9e3779b9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    ((x ^ (x >> 16)) >> 8) as f32 / 16777216.
}

fn comb(curve: &mut [[f32; 3]], style: u8) -> f32 {
    let [x, y, _] = curve[0];
    // Same brow centreline as human_procedural::brows, with a 44 mm span.
    let u = ((x.abs() * 1000. - 11.) / 44.).clamp(0., 1.);
    let arch = (3.35 * u).sin();
    let band = y * 1000. - 1615.03 - 3.4 * arch + 2.8 * u.powi(4);
    let (lift, thickness) = match style {
        1 => (2.7 - 1.8 * u, 1.65),
        2 => (3.6 * arch - 1., 1.15),
        3 => (1.5 - 3.4 * arch + 2.8 * u.powi(4), 1.25),
        _ => (0., 0.85),
    };
    if (style == 4 && band.abs() > 2.1) || (style == 2 && band < arch * 2. - 3.) {
        let root = curve[0];
        curve.fill(root);
    } else {
        let last = (curve.len() - 1) as f32;
        for (k, p) in curve.iter_mut().enumerate() {
            p[1] += lift * 0.001 * k as f32 / last;
        }
    }
    thickness
}

// Correlate coverage across neighbouring follicles independently of trim.
fn growth(pattern: u8, root: [f32; 3]) -> f32 {
    let [x, y, z] = root.map(|v| v * 1000.);
    let a = x.abs();
    let cheek = fade(y, 1516., 1538.) * fade(a, 19., 34.);
    match pattern {
        1 => 1. - cheek * fade(y - 0.32 * a, 1515., 1530.),
        2 => 1. - 0.88 * cheek,
        3 => {
            1. - fade(a, 16., 24.)
                * fade(36. - a, 0., 8.)
                * fade(y, 1519., 1527.)
                * fade(1553. - y, 0., 10.)
        }
        4 => {
            0.08 + 0.92
                * fade(
                    (x * 0.19 + z * 0.07).sin() + (y * 0.22 - x * 0.08).cos(),
                    -0.8,
                    0.6,
                )
        }
        _ => 1.,
    }
}

fn grow(curve: &mut [[f32; 3]], i: usize, bank: usize, shape: u8, grain: u8, mm: f32) -> f32 {
    let root = curve[0];
    let side = (root[0] / 0.055).clamp(-1., 1.);
    let lateral = side.abs();
    let lip = bank == 2;
    let [x, y, z] = root.map(|v| v * 1000.);
    // Banks select editing regions. A strand just above the jaw boundary
    // should have the same length as its neighbour just below it.
    let jaw = 1. - fade(y, 1511., 1542.) * fade(x.abs(), 17., 32.);
    let profile = match shape {
        2 => 0.48 + 0.24 * jaw,
        3 => (1. - fade(x.abs(), 14., 32.)) * fade(z, 65., 98.),
        4 => 0.,
        5 => (1. - 0.55 * lateral) * (0.85 + 0.15 * jaw),
        _ => 0.77 + 0.23 * jaw,
    };
    // Let the tips at the corners carry into the cheek without growing
    // the same curtain over the centre of the mouth.
    let length = if lip {
        mm.min(24.) * (0.89 + 0.11 * fade(x.abs(), 4., 16.))
    } else {
        mm * profile
    };
    if length == 0. {
        curve.fill(root);
        return 1.;
    }
    // Integrate equal arc steps. Sample the source tangent at each root,
    // then blend outwards and down, parting lip strands away from the mouth.
    let cheek = fade(x.abs(), 26., 65.);
    let under = fade(1510. - y, 0., 27.);
    let patch = (0.26 * x + 0.08 * y).sin() * (0.17 * y + 0.21 * z).sin();
    let variation = 0.83 + 0.06 * patch + 0.22 * (noise(i, 1) - 0.5);
    let taper = if lip {
        1.
    } else {
        1. - 0.28 * cheek
            - 0.21 * fade(x.abs(), 54., 72.)
            - 0.28 * fade(90. - z, 0., 52.) * (1. - cheek)
    };
    let neckline = 1. - 0.72 * fade(88. - z, 0., 24.) * fade(1512. - y, 0., 22.);
    let step = length * neckline * taper * variation * 0.001 / (curve.len() - 1) as f32;
    let normal = std::array::from_fn::<_, 3, _>(|j| (curve[1][j] - root[j]) * 1000.);
    let (wave, frequency) = match grain {
        1 => (0.06, 190.),
        2 => (0.58, 320.),
        3 => (0.96, 375.),
        _ => (0.26, 245.),
    };
    // Nearby roots share a wave. Keep strand variation within the lock.
    let phase = 0.48 * x + 0.28 * z + 0.09 * y + 1.4 * patch + noise(i, 2) * 1.55;
    let drift = (noise(i, 3) - 0.5) * 0.45;
    let forward = (noise(i, 4) - 0.5) * 0.49;
    let chin = fade(z, 75., 110.) * fade(1530. - y, 0., 12.);
    let part = (x / 8.).clamp(-1., 1.);
    let convergence = if matches!(shape, 3 | 5) { 0.55 } else { 0.28 };
    for k in 1..curve.len() {
        let arc = (k as f32 - 0.5) * step;
        let bend = 1. / (1. + arc * 180.);
        let (sin, cos) = (phase + arc * frequency).sin_cos();
        let sweep = if lip {
            part * (0.77 - 0.46 * fade(arc, 0.004, 0.018))
        } else {
            -side * (0.12 + 0.2 * cheek + convergence * fade(arc, 0.008, 0.042))
        };
        let mut d = [
            sweep + drift + wave * sin,
            -1.,
            forward + wave * cos + 0.40 * cheek + 0.21 * under + chin * (0.48 * bend - 0.16),
        ];
        for j in 0..3 {
            d[j] += normal[j] * bend * if lip { 1.0 } else { 1.25 - 0.48 * cheek };
        }
        // On sloping cheeks, the downward sweep can point into the skin.
        // Maintain an outward component near the root, releasing the
        // constraint as the fibre leaves the local tangent plane.
        let outward = d.iter().zip(normal).map(|(a, b)| a * b).sum::<f32>();
        let lift = (0.36 - outward).max(0.) * (1. - fade(arc, 0.002, 0.009));
        for j in 0..3 {
            d[j] += lift * normal[j];
        }
        let scale = step / d.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
        curve[k] = std::array::from_fn(|j| curve[k - 1][j] + scale * d[j]);
    }
    1.12
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn patterns_distinguish_cheeks_and_connectors() {
        let cheek = [0.045, 1.55, 0.090];
        let corner = [0.025, 1.535, 0.111];
        assert_eq!(growth(0, cheek), 1.);
        assert!(growth(1, cheek) < 0.1);
        assert!(growth(2, cheek) < 0.2);
        assert_eq!(growth(3, corner), 0.);
        assert_eq!(growth(3, cheek), 1.);
        assert_ne!(growth(4, cheek), growth(4, corner));
    }

    #[test]
    fn continuous_across_jaw_and_outward_at_root() {
        for style in [1, 2, 5] {
            let guide = |bank| {
                let mut p = [[0.041, 1.527, 0.093]; 13];
                p[1][0] += 0.0006;
                p[1][1] += 0.0008;
                grow(&mut p, 42, bank, style, 3, 42.);
                p
            };
            let cheek = guide(0);
            assert_eq!(cheek, guide(1));
            let [a, b, ..] = cheek;
            assert!(0.6 * (b[0] - a[0]) + 0.8 * (b[1] - a[1]) > 0.);
        }
    }

    #[test]
    fn stable_roots_and_limits() {
        let mut g = Groom::original(8.);
        g.beard_style = 1;
        assert_eq!(g.ceiling(8.), 65.);
        for bank in 0..BANKS.len() {
            let mut p = [[0.01, 1.53, 0.11]; 7];
            p[1][2] += 0.001;
            let root = p[0];
            let mut r = [0.0002; 7];
            Style::beard(&g, bank).apply(7, &mut p, &mut r, 190.);
            assert_eq!(p[0], root);
            let length: f32 = p
                .windows(2)
                .map(|w| {
                    (0..3)
                        .map(|i| (w[1][i] - w[0][i]).powi(2))
                        .sum::<f32>()
                        .sqrt()
                })
                .sum();
            assert!((0.015..=0.06501).contains(&length));
            if bank == 2 {
                assert!(length <= 0.02401);
            }
            assert!(r.iter().all(|&x| x <= 0.00025));
        }
    }
    #[test]
    fn moustache_only_hides_other_banks_and_respects_the_source_reset() {
        let mut g = Groom::original(8.);
        g.beard_style = 4;
        g.trim = 52.;
        g.restrict_beard(8.);
        assert_eq!(g.trim, 24.);
        let source = [[0.01, 1.52, 0.11], [0.01, 1.51, 0.112]];
        for (i, name) in BANKS.iter().enumerate() {
            let mut p = source;
            Style::beard(&g, i).apply(2, &mut p, &mut [0.0001; 2], g.trim);
            assert_eq!(p[0] != p[1], *name == "Upper lip");
            let mut original = source;
            Style::beard(&Groom::original(8.), i).apply(2, &mut original, &mut [0.0001; 2], 8.);
            assert_eq!(original, source);
        }
    }
    #[test]
    fn density_is_nested_and_brows_keep_anchors() {
        let mut g = Groom::original(8.);
        g.brow_style = 1;
        assert_eq!(g.trimmed(), 2);
        let mut count = |density| {
            g.density[1] = density;
            let mut p = [[0.02, 1.615, 0.1]; 200];
            Style::body(&g, 1).apply(2, &mut p, &mut [0.0001; 200], 7.);
            p.chunks_exact(2)
                .map(|v| {
                    assert_eq!(v[0], [0.02, 1.615, 0.1]);
                    v[1] != v[0]
                })
                .collect::<Vec<_>>()
        };

        let a = count(30);
        let b = count(80);
        assert!(a.iter().any(|&x| x));
        assert!(a.iter().zip(b).all(|(&x, y)| !x || y));
        assert!(count(0).iter().all(|&x| !x));
    }
}
