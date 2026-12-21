//! Area-weighted samples on the current T09 triangles, in renderer metres.
//! Bank boundaries use the reference landmarks in docs/beard-step.md.
use super::{fade, noise};

pub struct Root {
    pub ids: [u32; 3],
    pub weights: [f32; 3],
    pub point: [f32; 3],
    pub normal: [f32; 3],
}
pub type Layout = [Vec<Root>; 3];

fn coverage([x, y, z]: [f32; 3]) -> (usize, f32) {
    let a = x.abs();
    // Upper lip follows the drop towards the mouth corners.
    let lip = y + 4. * (a / 26.).powi(2);
    if a < 28. && z > 100. && (1543. ..1556.).contains(&lip) {
        return (
            2,
            1.8 * fade(lip, 1543., 1546.)
                * fade(1556. - lip, 0., 3.)
                * fade(28. - a, 0., 6.)
                * (0.35 + 0.65 * fade(a, 1., 5.)),
        );
    }
    // Follow the cheek from the mouth corner towards the sideburn.
    let side = fade(a, 28., 70.);
    let high = 1545. + 16. * side + 22. * fade(85. - z, 0., 44.);
    let cheek = fade(a, 23., 34.) * fade(high - y, 0., 13.) * fade(z, 30., 54.);
    // A soft connector wraps the outside of each mouth corner. This
    // stays lateral to the lips, joining moustache and chin coverage.
    let corner = fade(a, 20., 25.)
        * fade(34. - a, 0., 7.)
        * fade(1545. - y, 0., 7.)
        * fade(y, 1513., 1522.)
        * fade(z, 78., 101.);
    let chin = fade(1528. - y, 0., 9.) * (0.4 + 0.6 * fade(1519. - y, 0., 13.));
    let soul = fade(12. - a, 0., 7.) * fade(1531. - y, 0., 6.);
    // Taper back from the submental fold onto the neck. The forward
    // surface at y=1490 ends around z=75, before the chin projects.
    let low = 1478. + 0.006 * a * a + 13. * fade(87. - z, 0., 23.);
    let mask = fade(y - low, 0., 16.) * fade(z, 34., 50.);
    let density = 1.42 * mask * cheek.max(corner).max(chin.max(soul) * fade(z, 50., 86.));
    (usize::from(y < 1527. || a < 25.), density)
}

pub fn sample(vertices: &[[f32; 3]], triangles: &[[u32; 3]]) -> Layout {
    let mut banks = Layout::default();
    for (index, &ids) in triangles.iter().enumerate() {
        let a = vertices[ids[0] as usize];
        if !(1.45..1.61).contains(&a[1]) || a[2] < 0.015 || a[0].abs() > 0.10 {
            continue;
        }
        let [a, b, c] = ids.map(|id| vertices[id as usize].map(|v| v * 1000.));
        let edge = |p: [f32; 3]| [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
        let [x, y, z] = edge(b);
        let [u, v, w] = edge(c);
        let n = [y * w - z * v, z * u - x * w, x * v - y * u];
        let area2 = n.iter().map(|v| v * v).sum::<f32>().sqrt();
        if area2 < 1e-5 {
            continue;
        }
        let normal = n.map(|v| v / area2);
        // Rejection sample with an upper bound of 1.8 candidates/mmÂ².
        let count = (0.9 * area2 + noise(index, 81)) as usize;
        for j in 0..count {
            let k = index.wrapping_mul(65537).wrapping_add(j);
            let r = noise(k, 82).sqrt();
            let t = noise(k, 83);
            let weights = [1. - r, r * (1. - t), r * t];
            let p =
                std::array::from_fn(|i| a[i] * weights[0] + b[i] * weights[1] + c[i] * weights[2]);
            let (bank, density) = coverage(p);
            if density > noise(k, 84) * 1.8 {
                banks[bank].push(Root {
                    ids,
                    weights,
                    point: p.map(|v| v * 0.001),
                    normal,
                });
            }
        }
    }
    banks
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connector_spares_the_mouth() {
        for y in [1529., 1534., 1538.] {
            assert_eq!(coverage([17., y, 115.]).1, 0.);
            assert!(coverage([25., y, 110.]).1 > 1.);
        }
    }

    #[test]
    fn underside_keeps_triangle_attachment_and_lips_stay_clear() {
        let v = [[0., 1.495, 0.090], [0.01, 1.495, 0.090], [0., 1.495, 0.1]];
        let roots = sample(&v, &[[0, 1, 2]]);
        assert!(roots[1].len() > 15);
        for r in &roots[1] {
            assert_eq!(r.ids, [0, 1, 2]);
            assert!(r.normal[1] < -0.99);
            for i in 0..3 {
                let v: f32 = (0..3).map(|j| v[j][i] * r.weights[j]).sum();
                assert!((v - r.point[i]).abs() < 1e-6);
            }
        }
        for y in [1533., 1538., 1561.] {
            assert_eq!(coverage([8., y, 124.]).1, 0.);
        }
    }
}
