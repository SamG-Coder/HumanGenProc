//! PSN511 rigid anatomy. The SKE builders use millimetres in a standing
//! frame with subject left +X and superior +Z. Public surfaces use metres
//! with the assembly convention [x, z, -y].
//! Dimensions and relief are authored estimates from the original study.

use crate::Surface;
use glam::DVec3;
mod carpals;
mod digits;

fn g(x: f64, width: f64) -> f64 {
    (-(x / width).powi(2)).exp()
}

#[derive(Default)]
struct Mesh {
    points: Vec<DVec3>,
    // Triangle faces repeat their initial corner in the fourth slot.
    faces: Vec<[usize; 4]>,
}

impl Mesh {
    // Smooth along polygon edges only. Each directed edge of a closed
    // oriented manifold contributes once to the mean at its origin.
    fn smooth(&mut self) {
        let mut accum = vec![(DVec3::ZERO, 0u32); self.points.len()];
        for _ in 0..2 {
            accum.fill((DVec3::ZERO, 0));
            for &[a, b, c, d] in &self.faces {
                for (u, v) in [(a, b), (b, c), (c, d), (d, a)] {
                    if u != v {
                        accum[u].0 += self.points[v];
                        accum[u].1 += 1;
                    }
                }
            }
            for (p, &(sum, n)) in self.points.iter_mut().zip(&accum) {
                *p = p.lerp(sum / f64::from(n), 0.29);
            }
        }
    }

    fn surface(&self, left: bool) -> Surface {
        let vertices = self
            .points
            .iter()
            .map(|p| {
                let x = if left { p.x } else { -p.x };
                [x, p.z, -p.y].map(|v| (v * 0.001) as f32)
            })
            .collect();
        let mut triangles = Vec::with_capacity(2 * self.points.len() - 4);
        for f in &self.faces {
            let [a, b, c, d] = f.map(|v| v as u32);
            if a == d {
                triangles.push(if left { [a, b, c] } else { [a, c, b] });
            } else {
                let (b, d) = if left { (b, d) } else { (d, b) };

                // Split a folded quad on its other diagonal when the two
                // triangles on the first diagonal have opposing normals.
                let [p, q, r, s] = f.map(|i| self.points[i]);
                let diag = r - p;
                if (q - p).cross(diag).dot((s - p).cross(diag)) > 0. {
                    triangles.extend([[a, b, d], [b, c, d]]);
                } else {
                    triangles.extend([[a, b, c], [a, c, d]]);
                }
            }
        }
        Surface {
            vertices,
            triangles,
        }
    }
}

/// Generate the 54 hand bones in assembly name order from the original
/// ray profiles, wrist landmarks and inferred pose. The source
/// builder is PSN511/model/hands.py. See PSN511/research/hands.md for
/// the distinction between image observations and inferred proportions.
pub fn hands() -> Vec<(String, Surface)> {
    let mut out = Vec::with_capacity(54);
    digits::generate(&mut out);
    carpals::generate(&mut out);
    out.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Recover the original face sharing used for polygon-weighted normals.
/// The input must be a named hand surface returned by [hands]. Each
/// folded quad still has a single face ID when its diagonal flips.
pub fn polygon_ids(name: &str, surface: &Surface) -> Vec<u32> {
    let n = surface.triangles.len();
    if name.starts_with("Metacarpal ") || name.contains(" hand phalanx ") {
        // One strip per angular sample in the ray. Its two poles each
        // contribute a single triangle, with a row of quads between them.
        let rings = n / (2 * digits::SEG);
        let mut polygons = Vec::with_capacity(n);
        for column in 0..digits::SEG {
            let start = column * (rings + 1);
            polygons.push(start as u32);
            for id in start + 1..start + rings {
                polygons.extend([id as u32; 2]);
            }
            polygons.push((start + rings) as u32);
        }
        polygons
    } else {
        // Each carpal uses quads on both its loft and its harmonic caps.
        (0..n).map(|i| (i / 2) as u32).collect()
    }
}

#[cfg(test)]
mod tests;
