//! Style the existing guide banks in renderer coordinates (metres, Y up).
//! Follicles and attachment order never change. The longer shafts are
//! procedural design choices beyond the original short groom.
use super::Groom;
use human_life::hair::REGIONS;

pub const BANKS: [&str; 3] = ["Cheeks", "Jaw and chin", "Upper lip"];

#[derive(Default, PartialEq, Clone, Copy)]
pub struct Style {
    density: u8,
    thickness: u8,
    shape: u8,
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
            beard: None,
        }
    }
    pub fn beard(g: &Groom, i: usize) -> Self {
        Self {
            density: g.beard_density[i],
            thickness: 100,
            shape: g.beard_style,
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
            if noise(i, 0) >= f32::from(self.density) * 0.01 {
                curve.fill(root);
                continue;
            }
            let mut thickness = f32::from(self.thickness) * 0.01;
            if self.shape != 0 {
                thickness *= match self.beard {
                    Some(bank) => grow(curve, i, bank, self.shape, mm.min(65.) as f32),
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

fn grow(curve: &mut [[f32; 3]], i: usize, bank: usize, shape: u8, mm: f32) -> f32 {
    let root = curve[0];
    let side = (root[0] / 0.055).clamp(-1., 1.);
    let lateral = side.abs();
    let lip = bank == 2;
    let profile = match (shape, bank) {
        (2, 0) => 0.38,
        (2, 1) => 0.72,
        (3, 0) | (4, 0 | 1) => 0.,
        (3, 1) if lateral > 0.53 => 0.,
        (5, 0) => 0.42,
        (5, 1) => 1. - 0.68 * lateral,
        (_, 0) => 0.70,
        _ => 1.,
    };
    let length = if lip { mm.min(24.) } else { mm * profile };
    if length == 0. {
        curve.fill(root);
        return 1.;
    }
    // Integrate equal arc steps. Sample the source tangent at each root,
    // then blend outwards and down, parting lip strands away from the mouth.
    let step = length * (0.78 + 0.22 * noise(i, 1)) * 0.001 / (curve.len() - 1) as f32;
    let delta: [f32; 3] = std::array::from_fn(|j| curve[1][j] - root[j]);
    let norm = delta.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
    let phase = noise(i, 2) * std::f32::consts::TAU;
    let drift = (noise(i, 3) - 0.5) * 0.52;
    let forward = (noise(i, 4) - 0.5) * 0.56;
    // Transition from a forward-facing chin to a downward-facing underside.
    let front = ((root[2] - 0.074) / 0.044).clamp(0., 1.);
    for k in 1..curve.len() {
        let arc = (k as f32 - 0.5) * step;
        let bend = 1. / (1. + arc * 125.);
        let wave = phase + arc * 410.;
        let outward = if lip {
            (root[0] / 0.012).clamp(-1., 1.) * 1.28
        } else {
            side * (bend - 0.36)
        };
        let mut d = [
            outward + drift + 0.13 * wave.sin(),
            if lip { -0.62 } else { -1. },
            (front * 0.86 - 0.26) * bend + forward + 0.25 * wave.cos(),
        ];
        for j in 0..3 {
            d[j] += delta[j] / norm * bend * 0.46;
        }
        let scale = step / d.iter().map(|v| v * v).sum::<f32>().sqrt();
        curve[k] = std::array::from_fn(|j| curve[k - 1][j] + scale * d[j]);
    }
    1.24
}

#[cfg(test)]
mod tests {
    use super::*;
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
            assert!((0.018..=0.06501).contains(&length));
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
