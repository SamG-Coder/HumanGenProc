//! M1 geometry in canonical metres. No rendering or host dependencies.
pub mod import;
mod session;
mod synthetic;
pub use session::Session;

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub strands: Vec<Strand>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Strand {
    pub id: u32,
    pub triangle: u32,
    pub weights: [f32; 3],
    pub points: Vec<[f32; 3]>,
}

fn delta(a: [f32; 3], b: [f32; 3]) -> [f64; 3] {
    std::array::from_fn(|i| f64::from(a[i]) - f64::from(b[i]))
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f64 {
    delta(a, b).iter().map(|x| x * x).sum::<f64>().sqrt()
}

impl Strand {
    pub fn length_mm(&self) -> f64 {
        self.points
            .windows(2)
            .map(|pair| distance(pair[0], pair[1]))
            .sum::<f64>()
            * 1000.
    }

    // Keep fixed upload offsets even when the tip falls in the middle of a segment.
    fn trim(&mut self, cap_mm: f64) {
        let mut remaining = cap_mm / 1000.;
        for i in 1..self.points.len() {
            let (a, b) = (self.points[i - 1], self.points[i]);
            let length = distance(a, b);
            if length > remaining {
                let tip = std::array::from_fn(|k| {
                    let start = f64::from(a[k]);
                    (start + (f64::from(b[k]) - start) * (remaining / length)) as f32
                });
                self.points[i..].fill(tip);
                return;
            }
            remaining -= length;
        }
    }
}

impl Patch {
    /// Check a chin-only input before allowing any preview. Bounds describe M1's
    /// memory and coordinate domain, not anatomical limits.
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=16_384).contains(&self.strands.len())
            || self.vertices.len() > 100_000
            || self.triangles.len() > 200_000
        {
            return Err("Patch outside the M1 budget".into());
        }
        let valid = |p: &[f32; 3]| p.iter().all(|v| v.abs() <= 5.);
        if !self.vertices.iter().all(valid) {
            return Err("Invalid patch vertex".into());
        }
        for (i, t) in self.triangles.iter().enumerate() {
            if t.iter().any(|&idx| idx as usize >= self.vertices.len()) {
                return Err(format!("Missing vertex of triangle {i}"));
            }
            let [a, b, c] = t.map(|idx| self.vertices[idx as usize]);
            let (u, v) = (delta(b, a), delta(c, a));
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            if cross.iter().all(|&x| x == 0.) {
                return Err(format!("Degenerate triangle {i}"));
            }
        }
        let mut ids = BTreeSet::new();
        for s in &self.strands {
            if !ids.insert(s.id)
                || !(2..=32).contains(&s.points.len())
                || !s.points.iter().all(valid)
            {
                return Err(format!("Duplicate or invalid strand {}", s.id));
            }
            let t = self
                .triangles
                .get(s.triangle as usize)
                .ok_or_else(|| format!("Missing anchor for {}", s.id))?;
            if !s.weights.iter().all(|w| (-1e-5..=1.00001).contains(w))
                || (s.weights.iter().sum::<f32>() - 1.).abs() > 1e-5
            {
                return Err(format!("Invalid barycentric weights for {}", s.id));
            }
            let root = std::array::from_fn(|axis| {
                t.iter()
                    .zip(s.weights)
                    .map(|(&idx, w)| self.vertices[idx as usize][axis] * w)
                    .sum()
            });
            if distance(root, s.points[0]) > 0.00005 {
                return Err(format!("Root {} exceeds 0.05 mm drift", s.id));
            }
        }
        Ok(())
    }
}
