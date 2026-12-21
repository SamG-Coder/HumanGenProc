//! Seven paired tarsals from PSN511/model/tarsals.py and adjust.py.
//! Work in the recipe's left-foot millimetres until the standing adjustment.
use crate::{Surface, sampling::Rng};
use glam::{DVec3, Vec3};

mod field;
mod grid;
mod relief;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bone {
    Talus,
    Calcaneus,
    Navicular,
    Cuboid,
    Medial,
    Intermediate,
    Lateral,
}

const BONES: [(Bone, &str); 7] = [
    (Bone::Talus, "Talus"),
    (Bone::Calcaneus, "Calcaneus"),
    (Bone::Navicular, "Navicular"),
    (Bone::Cuboid, "Cuboid"),
    (Bone::Medial, "Medial cuneiform"),
    (Bone::Intermediate, "Intermediate cuneiform"),
    (Bone::Lateral, "Lateral cuneiform"),
];

// A closed oriented quad ring has one outgoing edge at each corner.
// Avoid counting either triangulation diagonal as a neighbor.
struct Rings {
    starts: Vec<usize>,
    indices: Vec<usize>,
}

impl Rings {
    fn new(n: usize, faces: &[[u32; 4]]) -> Self {
        let mut starts = vec![0usize; n + 1];
        for f in faces {
            for &v in f {
                starts[v as usize + 1] += 1;
            }
        }
        for i in 0..n {
            starts[i + 1] += starts[i];
        }
        let mut cursor = starts.clone();
        let mut indices = vec![0usize; 4 * faces.len()];
        for f in faces {
            for i in 0..4 {
                let k = &mut cursor[f[i] as usize];
                indices[*k] = f[(i + 1) % 4] as usize;
                *k += 1;
            }
        }
        Self { starts, indices }
    }

    fn neighbors(&self, i: usize) -> &[usize] {
        &self.indices[self.starts[i]..self.starts[i + 1]]
    }

    fn smooth(&self, points: &mut Vec<Vec3>) {
        let mut next = points.clone();
        for _ in 0..4 {
            for (i, p) in next.iter_mut().enumerate() {
                let adj = self.neighbors(i);
                let mean = adj.iter().map(|&v| points[v]).sum::<Vec3>() / adj.len() as f32;
                *p = points[i].lerp(mean, 0.58);
            }
            std::mem::swap(points, &mut next);
        }
    }

    fn relax<T>(&self, data: &mut Vec<T>, steps: usize)
    where
        T: Copy + std::iter::Sum + std::ops::Mul<f64, Output = T> + std::ops::Add<Output = T>,
    {
        let mut next = data.clone();
        for _ in 0..steps {
            for (i, dst) in next.iter_mut().enumerate() {
                let adj = self.neighbors(i);
                let sum = adj.iter().map(|&v| data[v]).sum::<T>();
                *dst = data[i] * 0.32 + sum * (0.68 / adj.len() as f64);
            }
            std::mem::swap(data, &mut next);
        }
    }
}

fn normals(vertices: &[Vec3], faces: &[[u32; 4]]) -> Vec<DVec3> {
    let mut sums = vec![Vec3::ZERO; vertices.len()];
    for face in faces {
        let q = face.map(|v| vertices[v as usize]);
        let normal = (q[2] - q[0]).cross(q[3] - q[1]).normalize_or_zero();
        for i in 0..4 {
            let a = q[(i + 3) % 4] - q[i];
            let b = q[(i + 1) % 4] - q[i];
            sums[face[i] as usize] += normal * a.angle_between(b);
        }
    }
    sums.into_iter()
        .map(|n| n.normalize_or_zero().as_dvec3())
        .collect()
}

// The direction samples use row-major NumPy draws for both the ten by
// three field and the transposed three by twelve field.
struct Waves<const N: usize> {
    directions: [DVec3; N],
    phases: [f64; N],
}

impl<const N: usize> Waves<N> {
    fn new(rng: &mut Rng, frequency: f64, transposed: bool) -> Self {
        let mut directions = [DVec3::ZERO; N];
        for i in 0..3 * N {
            let (row, axis) = if transposed {
                (i % N, i / N)
            } else {
                (i / 3, i % 3)
            };
            directions[row][axis] = rng.normal();
        }
        for d in &mut directions {
            *d = d.normalize() * frequency;
        }
        let phases = std::array::from_fn(|_| {
            if transposed {
                6. * rng.random() - 3.
            } else {
                (628. / 100.) * rng.random() // Exact upper bound from the recipe.
            }
        });
        Self { directions, phases }
    }

    // Evaluate one direction over neighboring points at a time. This keeps
    // sine arguments local while retaining each point's exact summation order.
    fn fill(&self, points: &[DVec3], out: &mut [f64]) {
        debug_assert_eq!(points.len(), out.len());
        out.fill(-0.);
        for (&direction, &phase) in self.directions.iter().zip(&self.phases) {
            for (point, value) in points.iter().zip(out.iter_mut()) {
                *value += (point.dot(direction) + phase).sin();
            }
        }
    }
}

fn remodel(
    bone: Bone,
    name: &str,
    sign: i32,
    rings: &Rings,
    vertices: &[Vec3],
    relief: &[(f64, f64)],
    normals: &[DVec3],
) -> Vec<[f32; 3]> {
    let mut rng = Rng::seed((511 + name.bytes().map(i32::from).sum::<i32>() + sign) as u64);
    let waves = [(9., 0.22), (4.5, 0.11), (2.6, 0.075)].map(|(w, amp)| {
        (
            Waves::<10>::new(&mut rng, std::f64::consts::TAU / w, false),
            amp,
        )
    });
    let mut q: Vec<_> = vertices.iter().map(|v| v.as_dvec3()).collect();
    let (mut disp, mut free): (Vec<f64>, Vec<f64>) = relief.iter().copied().unzip();
    let mut values = vec![0.; q.len()];
    for (wave, amp) in &waves {
        wave.fill(&q, &mut values);
        for ((d, f), wave_value) in disp.iter_mut().zip(&free).zip(&values) {
            *d += f * amp * wave_value / 2.24;
        }
    }
    for (d, p) in disp.iter_mut().zip(&q) {
        *d *= ((p.z - 0.28) / 4.).clamp(0., 1.);
    }
    rings.relax(&mut disp, 2);
    let navicular = bone == Bone::Navicular;
    let scale = if navicular { 0.56 } else { 1. };
    for i in 0..q.len() {
        q[i] += normals[i] * (scale * disp[i]);
        // The original Z view follows the in-place displacement, then
        // stays on that array when the first relaxation allocates a new one.
        free[i] *= ((q[i].z - 1.) / 3.).clamp(0., 1.);
    }
    rings.relax(&mut q, if navicular { 5 } else { 2 });

    let mut rng = Rng::seed((174 + sign + name.len() as i32) as u64);
    let grain = Waves::<12>::new(&mut rng, std::f64::consts::PI * 0.96, true);
    grain.fill(&q, &mut values);
    q.into_iter()
        .enumerate()
        .map(|(i, mut p)| {
            let g = values[i] / 2.45;
            let pits = (g - 0.89).clamp(0., 1.);
            let amount = free[i] * if navicular { 0.52 } else { 1. };
            p += normals[i] * (amount * (-0.24 * pits + 0.043 * g));
            if bone == Bone::Calcaneus {
                p.z += 0.70 * ((11. - p.z) / 11.).clamp(0., 1.).powi(2);
            }
            // adjust.py moves each foot 24 mm outwards in standing pose.
            let x = (p.x as f32 + 24.) * sign as f32;
            [x / 1000., p.z as f32 / 1000., -p.y as f32 / 1000.]
        })
        .collect()
}

/// Rebuild both feet's seven hindfoot and midfoot bones in canonical metres.
/// Consecutive pairs of triangles belong to one original quad.
pub fn generate() -> Vec<(String, Surface)> {
    let mut out = Vec::with_capacity(14);
    for (bone, name) in BONES {
        let (mut positions, faces) = grid::sample(bone);
        let rings = Rings::new(positions.len(), &faces);
        rings.smooth(&mut positions);
        let mut normals = normals(&positions, &faces);
        rings.relax(&mut normals, 7);
        // Both sides share the same smoothed surface before seeded remodeling.
        let relief: Vec<_> = positions
            .iter()
            .map(|p| relief::relief(bone, p.as_dvec3()))
            .collect();
        for (sign, side) in [(1, "left"), (-1, "right")] {
            let vertices = remodel(bone, name, sign, &rings, &positions, &relief, &normals);
            let triangles = faces
                .iter()
                .flat_map(|&[a, b, c, d]| {
                    if sign == 1 {
                        [[a, b, c], [a, c, d]]
                    } else {
                        [[d, c, b], [d, b, a]]
                    }
                })
                .collect();
            out.push((
                format!("{name} - {side}"),
                Surface {
                    vertices,
                    triangles,
                },
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests;
