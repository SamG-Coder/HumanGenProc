//! Signed fields, with negative samples inside the tooth. The study used
//! single precision for its grid and section coordinates, promoted to f64
//! for height-dependent calculations and the final interproximal cuts.
use super::{
    Tooth, cubic, cubic32, g, g32,
    profile::{Profiles, Section},
    smooth_max, smooth_min, superellipse,
};
use std::f64::consts::PI;

impl Tooth {
    fn root_field(&self, profiles: &Profiles, k: usize, x: f32, y: f32, h: f32, s: Section) -> f64 {
        let multiple = !profiles.roots.is_empty();
        let u = (x - s.cx) / s.rx;
        let v = (y - s.cy) / s.ry;
        let t = f64::from(h) / profiles.base;
        let groove = if multiple {
            0.058
        } else if self.upper && self.class < 3 {
            0.034
        } else if self.class == 3 {
            0.086
        } else {
            0.115
        };
        let u = f64::from(u)
            * (1.
                + f64::from(groove * g32((v - 0.035) / 0.337))
                    * g((t - 0.431) / 0.31)
                    * f64::from(0.79 + 0.228 * crate::field_math::tanh(u))
                    * cubic(t / 0.133));
        let p = 2.03 + if multiple { 0.044 } else { 0.105 } * g((t - 0.461) / 0.4);
        let scale = f64::from((s.rx * s.ry).sqrt());
        let mut trunk =
            (superellipse(u, f64::from(v), p) * scale).max(profiles.base - f64::from(h));
        if !multiple {
            return trunk;
        }

        // Vault between the branches. Curvature is different at the
        // two-rooted upper premolar and at both sets of molars.
        let furcation = -profiles.base;
        let vault = if self.class == 4 {
            f64::from(0.184 + (1.14 * g32((y - 0.09) / 0.98) + 0.109 * x))
        } else if self.upper {
            f64::from(
                0.184
                    + (1.05 * g32((x + 0.036) / 1.04) * g32((y + 2.42) / 2.01)
                        + 1.03 * g32(y / 0.961)),
            )
        } else {
            0.184 + (f64::from(1.22 * g32((x + 0.074) / 1.02)) - f64::from(0.171 * y) / self.b)
        };
        trunk = smooth_max(trunk, vault - furcation - f64::from(h), 0.484);
        for (j, sections) in profiles.roots.iter().enumerate() {
            let root = sections[k];
            let tip = self.apices[j].z;
            let t = f64::from(h) / tip;
            let dx = (x - root.cx) / root.rx;
            let dy = (y - root.cy) / root.ry;
            // The grooves on the palatal and buccal branches are perpendicular.
            let norm = if !self.upper || (self.class != 4 && j < 2) {
                let groove = if !self.upper && j == 0 { 0.187 } else { 0.101 };
                let dx = f64::from(dx)
                    * (1. + f64::from(groove * g32((dy - 0.06) / 0.302)) * g((t - 0.52) / 0.36));
                (dx * dx + f64::from(dy * dy)).sqrt()
            } else {
                let dy = f64::from(dy)
                    * (1. + f64::from(0.076 * g32((dx - 0.05) / 0.38)) * g((t - 0.48) / 0.4));
                (f64::from(dx * dx) + dy * dy).sqrt()
            };
            let r = (norm - 1.) * f64::from((root.rx * root.ry).sqrt());
            let root = r.max(tip - f64::from(h)).max(f64::from(h) - tip * 0.016);
            trunk = smooth_min(trunk, root, if self.class == 8 { 0.93 } else { 0.786 });
        }

        let weight = g((f64::from(h) + furcation * 0.922) / (furcation * 0.668))
            * f64::from(cubic32(-h / 0.87));
        if self.class >= 6 {
            let buccal = f64::from(0.64 * g32((x + 0.047 * h) / 0.923))
                * cubic((-f64::from(y) / self.b - 0.281) / 0.39);
            let lingual = if self.upper {
                f64::from(0.41 * g32(y / 1.01))
                    * cubic((f64::from(x.abs()) / self.a - 0.244) / 0.384)
            } else {
                f64::from(0.49 * g32((x - 0.044 * h) / 1.06))
                    * cubic((f64::from(y) / self.b - 0.29) / 0.39)
            };
            trunk += weight * (buccal + lingual);
        } else {
            trunk += weight
                * (f64::from(0.308 * g32((y + 0.198) / 0.857))
                    * cubic((f64::from(x.abs()) / self.a - 0.272) / 0.346));
        }
        trunk
    }

    fn junction(&self, x: f32) -> f64 {
        let ascent = match self.class {
            1 | 2 => 1.77,
            3 => 1.14,
            4 | 5 => 0.67,
            _ => 0.38,
        };
        let arc = PI * (f64::from(x.abs()) / (self.a + 0.23)).clamp(0., 1.);
        ascent * (0.5 - 0.5 * arc.cos()) * f64::from(1. - 0.139 * crate::field_math::tanh(x))
            - 0.31 * g(f64::from(x) / (self.a * 0.58))
    }

    fn facets(&self, x: f32, y: f32, h: f32, mut field: f64) -> f64 {
        let (dx, dy) = self.inclination(f64::from(h - 0.16));
        let (x, y) = (f64::from(x) + dx, f64::from(y) + dy);
        let world_x = self.side * (self.center.x + x * self.tangent.x + y * self.lingual.x);
        let world_y = self.center.y + x * self.tangent.y + y * self.lingual.y;
        let world_z = self.center.z + f64::from(h) * self.crown;
        for contact in &self.contacts {
            let (dx, dy) = (world_x - contact.origin.x, world_y - contact.origin.y);
            let normal = contact.normal;
            let depth = contact.direction * (normal.x * dx + normal.y * dy);
            let along = -normal.y * dx + normal.x * dy;
            let curve = 0.016 * along.powi(2) + 0.016 * (world_z - contact.origin.z).powi(2);
            let facet = depth + 0.018 + curve.min(0.49) * f64::from(cubic32(h / 3.5));
            field = smooth_max(field, facet, 0.267);
        }
        field
    }

    pub(super) fn grid(&self, xs: &[f32], ys: &[f32], levels: &[f32]) -> Vec<f64> {
        let profiles = self.profiles(levels);
        let table = self.table();
        let roundoff = match self.class {
            1 => 0.793,
            2 => 0.925,
            3 => 0.905,
            4 | 5 => 1.024,
            _ => 1.202,
        };
        let mut caps = vec![f64::NAN; xs.len() * ys.len()];
        let mut lace = Vec::with_capacity(xs.len() * levels.len());
        for &x in xs {
            let junction = self.junction(x);
            lace.extend(levels.iter().map(|&h| {
                let delta = f64::from(h) - junction;
                0.053 * g((delta + 0.046) / 0.224) - 0.022 * g((delta - 0.292) / 0.201)
            }));
        }
        let sample = |index: usize| {
            let col = index / levels.len();
            let k = index % levels.len();
            let i = col / ys.len();
            let (x, y, h) = (xs[i], ys[col % ys.len()], levels[k]);
            let mut s = profiles.trunk[k];
            let v = (y - s.cy) / s.ry;
            s.rx += profiles.collar[k] * (1. - 0.54 * cubic32((v.abs() - 0.276) / 0.616));
            let shape = if h < 0. {
                self.root_field(&profiles, k, x, y, h, s)
            } else {
                let u = (x - s.cx) / s.rx;
                let t = f64::from(h) / self.tip.z;
                let envelope = if self.class <= 3 {
                    self.anterior(u, v, s.ry, t)
                } else {
                    self.posterior(u, v, s.rx, s.ry, t)
                };
                if caps[col].is_nan() {
                    caps[col] = if self.class <= 3 {
                        self.anterior_cap(f64::from(x), f64::from(y))
                    } else {
                        self.posterior_cap(x, y, &table)
                    };
                }
                smooth_max(
                    envelope * f64::from((s.rx * s.ry).sqrt()),
                    f64::from(h) - caps[col],
                    roundoff,
                )
            };
            let value = (f64::from(shape as f32) + lace[i * levels.len() + k]) as f32;
            self.facets(x, y, h, f64::from(value))
        };
        let center = [xs, ys, levels].map(|axis| axis.partition_point(|&v| v < 0.));
        sample_surface([xs.len(), ys.len(), levels.len()], center, sample)
    }
}

// A tooth has one connected shell, including the furcation. Start at
// the central neck and follow sign-changing edges across the four grid
// squares incident on each one. This evaluates the full formula on both
// endpoints of every crossing without evaluating the bulk of the tooth.
fn sample_surface(
    dims: [usize; 3],
    center: [usize; 3],
    mut sample: impl FnMut(usize) -> f64,
) -> Vec<f64> {
    let stride = [dims[1] * dims[2], dims[2], 1];
    let mut grid = vec![f64::NAN; dims.iter().product()];
    let mut seen = vec![0u8; grid.len()];
    let mut stack = Vec::new();
    let start = center[0] * stride[0] + center[1] * stride[1] + center[2];
    let mut first = start;
    grid[first] = sample(first);
    assert!(grid[first] < 0.);
    while grid[first] < 0. {
        first += 1;
        grid[first] = sample(first);
    }
    stack.push((first - 1, 2));
    seen[first - 1] = 4;
    let mut ambiguous = false;
    while let Some((p, axis)) = stack.pop() {
        let q = p + stride[axis];
        let inside = grid[p] < 0.;
        for j in [(axis + 1) % 3, (axis + 2) % 3] {
            let d = stride[j];
            for (r, s, offset) in [(p - d, q - d, d), (p + d, q + d, 0)] {
                if grid[r].is_nan() {
                    grid[r] = sample(r);
                }
                if grid[s].is_nan() {
                    grid[s] = sample(s);
                }
                let mut visit = |index: usize, k: usize| {
                    if seen[index] & (1 << k) == 0 {
                        seen[index] |= 1 << k;
                        stack.push((index, k));
                    }
                };
                let side1 = (grid[r] < 0.) != inside;
                let side2 = (grid[s] < 0.) == inside;
                if side1 {
                    visit(p - offset, j);
                }
                if side2 {
                    visit(q - offset, j);
                }
                if side1 == side2 {
                    visit(r, axis);
                }
                ambiguous |= side1 && side2;
            }
        }
    }

    // Unknown runs lie strictly between crossings. Only their sign will
    // be queried. Ambiguous squares and the six neighbours of each of
    // their corners are already sampled from two incident crossings.
    let mut sign = 1.;
    for value in &mut grid {
        if value.is_nan() {
            *value = sign;
        } else {
            sign = if *value < 0. { -1. } else { 1. };
        }
    }
    if ambiguous {
        resolve(&mut grid, dims);
    }
    grid
}
// Remove diagonal two-in/two-out squares in the same iteration order as
// the sampled study. The initial pass selects the nearest sample. Later
// passes remove the nearest interior sample to avoid oscillation.
fn resolve(grid: &mut [f64], dims: [usize; 3]) {
    let stride = [dims[1] * dims[2], dims[2], 1];
    for pass in 0..10 {
        let mut found = false;
        for [a, b, c] in [[1, 2, 0], [0, 2, 1], [0, 1, 2]] {
            let (u, v) = (stride[a], stride[b]);
            let mut squares = Vec::new();
            for i in 0..dims[a] - 1 {
                for j in 0..dims[b] - 1 {
                    let base = i * u + j * v;
                    for k in 0..dims[c] {
                        let p = base + k * stride[c];
                        let inside = grid[p] < 0.;
                        if inside != (grid[p + u] < 0.)
                            && inside != (grid[p + v] < 0.)
                            && inside == (grid[p + u + v] < 0.)
                        {
                            squares.push(p);
                        }
                    }
                }
            }
            found |= !squares.is_empty();
            for p in squares {
                let ids = [p, p + u + v, p + u, p + v];
                let z = ids.map(|j| grid[j]);
                if z[0] * z[2] >= 0. || z[1] * z[3] >= 0. || z[0] * z[1] <= 0. {
                    continue;
                }
                let mut best = 0;
                let mut min = f64::INFINITY;
                for (index, &value) in z.iter().enumerate() {
                    if (pass == 0 || value < 0.) && value.abs() < min {
                        best = index;
                        min = value.abs();
                    }
                }
                grid[ids[best]] = (min * 0.4).max(0.005).copysign(-z[best]);
            }
        }
        if !found {
            return;
        }
    }
    panic!("ambiguous dental surface");
}
