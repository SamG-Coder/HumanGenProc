//! A smoothed linear radial basis field, evaluated lazily on a regular grid.
//! Interpolate offsets at the eight neighboring samples. Outside the grid the
//! offset stays constant along each clamped axis, without clipping the point.

use super::V;
use std::array::from_fn;
use std::collections::HashMap;

type D = [f64; 3];
const MAX_LANDMARKS: usize = 256;
const CACHE_LIMIT: usize = 65_536;

/// Matching world-space points in the source and destination Z-up frames.
#[derive(Clone, Copy, Debug)]
pub struct Landmark {
    pub source_mm: [f32; 3],
    pub target_mm: [f64; 3],
}

/// Isotropic registration lattice. Each axis has one more sample than cells.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub origin_mm: [f64; 3],
    pub cells: [u16; 3],
    pub step_mm: f64,
}

/// The solved field and its bounded cache. Reuse one field for every object
/// registered against the same landmark pairs.
pub struct Registration {
    grid: Grid,
    points: Vec<D>,
    coefficients: Vec<D>,
    cache: HashMap<[u16; 3], D>,
}

fn kernel(a: D, b: D) -> f64 {
    let [x, y, z] = from_fn(|i| a[i] - b[i]);
    -(x * x + y * y + z * z).sqrt()
}

// Solve the augmented radial basis system with partial pivoting. The last
// unknown is the affine constant. The three displacement axes share pivots.
fn solve(points: &[D], landmarks: &[Landmark], smoothing: f64) -> Result<Vec<D>, String> {
    let n = points.len();
    let mut matrix = vec![vec![0.; n + 4]; n + 1];
    for (i, &p) in points.iter().enumerate() {
        for (j, &q) in points.iter().enumerate() {
            matrix[i][j] = kernel(p, q);
        }
        matrix[i][i] += smoothing;
        matrix[i][n] = 1.;
        matrix[n][i] = 1.;
        for (d, x) in p.into_iter().enumerate() {
            matrix[i][n + 1 + d] = landmarks[i].target_mm[d] - x;
        }
    }
    for i in 0..=n {
        let mut pivot = i;
        for j in i + 1..=n {
            if matrix[j][i].abs() > matrix[pivot][i].abs() {
                pivot = j;
            }
        }
        matrix.swap(i, pivot);
        let (front, rest) = matrix.split_at_mut(i + 1);
        let p = &front[i];
        if !p[i].is_finite() || p[i].abs() <= 1e-18 {
            return Err("Singular sweep registration system".into());
        }
        for row in rest {
            let factor = row[i] / p[i];
            for k in i + 1..n + 4 {
                row[k] -= factor * p[k];
            }
        }
    }
    let mut coefficients = vec![[0.; 3]; n + 1];
    for i in (0..=n).rev() {
        let row = &matrix[i];
        let mut value = [row[n + 1], row[n + 2], row[n + 3]];
        for j in i + 1..=n {
            for (v, c) in value.iter_mut().zip(coefficients[j]) {
                *v -= row[j] * c;
            }
        }
        coefficients[i] = value.map(|x| x / row[i]);
        if !coefficients[i].iter().all(|x| x.is_finite()) {
            return Err("Non-finite sweep registration coefficients".into());
        }
    }
    Ok(coefficients)
}

impl Registration {
    /// Solve from 1 to 256 supplied landmark pairs. Smoothing is a finite
    /// non-negative diagonal term. A value of zero requests interpolation.
    pub fn new(landmarks: &[Landmark], grid: Grid, smoothing: f64) -> Result<Self, String> {
        if !(1..=MAX_LANDMARKS).contains(&landmarks.len()) {
            return Err("Registration needs between 1 and 256 landmarks".into());
        }
        if !smoothing.is_finite()
            || smoothing < 0.
            || !grid.step_mm.is_finite()
            || grid.step_mm <= 0.
            || grid.cells.contains(&0)
            || grid.origin_mm.into_iter().zip(grid.cells).any(|(a, n)| {
                let end = a + grid.step_mm * f64::from(n);
                !a.is_finite() || !end.is_finite() || end <= a
            })
        {
            return Err("Invalid registration grid or smoothing".into());
        }
        if landmarks.iter().any(|l| {
            !l.source_mm.iter().all(|x| x.is_finite()) || !l.target_mm.iter().all(|x| x.is_finite())
        }) {
            return Err("Non-finite registration landmark".into());
        }
        let points: Vec<_> = landmarks
            .iter()
            .map(|l| l.source_mm.map(f64::from))
            .collect();
        let coefficients = solve(&points, landmarks, smoothing)?;
        Ok(Self {
            grid,
            points,
            coefficients,
            cache: HashMap::new(),
        })
    }

    fn displacement(&mut self, index: [u16; 3]) -> D {
        if let Some(v) = self.cache.get(&index) {
            return *v;
        }
        let sample = from_fn(|i| self.grid.origin_mm[i] + self.grid.step_mm * f64::from(index[i]));
        let mut offset = [0.; 3];
        for (&p, &c) in self.points.iter().zip(&self.coefficients) {
            let weight = kernel(sample, p);
            for d in 0..3 {
                offset[d] += weight * c[d];
            }
        }
        let shift = self.coefficients[self.points.len()];
        let value = from_fn(|d| offset[d] + shift[d]);
        if self.cache.len() >= CACHE_LIMIT {
            self.cache.clear();
        }
        self.cache.insert(index, value);
        value
    }

    pub(super) fn warp(&mut self, point: V) -> Result<V, String> {
        let grid = self.grid;
        let q: D = from_fn(|i| {
            let f = (f64::from(point[i]) - grid.origin_mm[i]) / grid.step_mm;
            f.clamp(0., f64::from(grid.cells[i]))
        });
        let mut offset = [0.; 3];
        for corner in 0..8 {
            let mut weight = 1.;
            let index = from_fn(|d| {
                let lower = q[d] as u16;
                let fraction = q[d] - f64::from(lower);
                if (corner >> (2 - d)) & 1 == 0 {
                    weight *= 1. - fraction;
                    lower
                } else {
                    weight *= fraction;
                    lower.saturating_add(1).min(grid.cells[d])
                }
            });
            if weight == 0. {
                continue;
            }
            let v = self.displacement(index);
            for d in 0..3 {
                offset[d] += v[d] * weight;
            }
        }
        let result: V = from_fn(|d| (f64::from(point[d]) + offset[d]) as f32);
        if !result.iter().all(|x| x.is_finite()) {
            return Err("Sweep registration exceeded the coordinate range".into());
        }
        Ok(result)
    }
}
