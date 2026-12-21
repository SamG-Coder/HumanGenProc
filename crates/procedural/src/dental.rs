//! PSN 511 dentition from the arch, crown and root guides in model/dental.py.
//! Each tooth is an independent signed field. Local distances are in millimetres.

mod crown;
mod field;
mod layout;
mod neutral;
mod profile;
mod table;
#[cfg(test)]
mod tests;

use crate::{Surface, ossicles::volume::surface_nets};
use glam::DVec3;

const PITCH: f64 = 0.133;

struct Tooth {
    class: usize,
    upper: bool,
    side: f64,
    width: f64,
    depth: f64,
    a: f64,
    b: f64,
    tangent: DVec3,
    lingual: DVec3,
    crown: f64,
    center: DVec3,
    apices: Vec<DVec3>,
    tip: DVec3,
    contacts: Vec<layout::Contact>,
    noise: [f64; 36],
    relief: f64,
}

fn cubic(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn cubic32(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn g(x: f64) -> f64 {
    (-x * x).exp()
}
fn g32(x: f32) -> f32 {
    crate::field_math::exp(-x * x)
}

fn superellipse(x: f64, y: f64, p: f64) -> f64 {
    (x.abs().powf(p) + y.abs().powf(p)).powf(1. / p) - 1.
}

fn smooth_min(x: f64, y: f64, k: f64) -> f64 {
    x.min(y) - (0.25 / k) * (k - (x - y).abs()).max(0.).powi(2)
}

fn smooth_max(x: f64, y: f64, k: f64) -> f64 {
    -smooth_min(-x, -y, k)
}

fn smooth(vertices: &mut [DVec3], quads: &[[u32; 4]]) {
    let mut weights = vec![0_u8; vertices.len()];
    for &i in quads.iter().flatten() {
        weights[i as usize] += 1;
    }
    let mut sums = vec![DVec3::ZERO; vertices.len()];
    for factor in [0.409, 0.307, -0.235] {
        sums.fill(DVec3::ZERO);
        for face in quads {
            for j in 0..4 {
                sums[face[j] as usize] += vertices[face[(j + 3) % 4] as usize];
            }
        }
        for ((p, &sum), &count) in vertices.iter_mut().zip(&sums).zip(&weights) {
            *p += factor * (sum / f64::from(count) - *p);
        }
    }
}

impl Tooth {
    fn inclination(&self, offset: f64) -> (f64, f64) {
        if self.class > 3 {
            return (0., 0.);
        }
        let t = cubic(offset / (self.tip.z - 0.24));
        let y = if self.upper {
            [0.07, 0.272, 0.171]
        } else {
            [-0.256, -0.387, -0.346]
        };
        ((0.064 * self.noise[19] - 0.018) * t, y[self.class - 1] * t)
    }

    fn axes(&self) -> [Vec<f32>; 3] {
        let low = [
            -self.width * 0.5 - 1.69,
            -self.depth * 0.5 - 1.59,
            self.apices.iter().map(|p| p.z).fold(0., f64::min) - 1.03,
        ];
        let high = [
            self.width * 0.5 + 1.69,
            self.depth * 0.5 + 1.69,
            self.tip.z + 1.84,
        ];
        std::array::from_fn(|k| {
            let size = ((high[k] - low[k]) / PITCH).ceil() as usize;
            let shift = (0.034 * (k + 1) as f64) as f32;
            (0..size)
                .map(|j| (low[k] + f64::from(PITCH as f32 * (j as f32 + shift))) as f32)
                .collect()
        })
    }

    fn raw(&self) -> (Vec<[f32; 3]>, Vec<[u32; 4]>) {
        let axes = self.axes();
        let origin = DVec3::from_array(std::array::from_fn(|k| f64::from(axes[k][0])));
        let dims = axes.each_ref().map(Vec::len);
        let grid = self.grid(&axes[0], &axes[1], &axes[2]);

        let (mut points, mut quads) = surface_nets(dims, &grid);
        drop(grid);
        for p in &mut points {
            *p = *p * PITCH + origin;
            let (dx, dy) = self.inclination(p.z - 0.16);
            p.x += dx;
            p.y += dy;
            p.z -= self.relief * cubic((p.z - 0.97) / 3.49);
        }
        smooth(&mut points, &quads);
        if self.side * self.crown < 0. {
            for quad in &mut quads {
                quad.reverse();
            }
        }
        let vertices = points
            .into_iter()
            .map(|p| {
                let world = self.center
                    + (p.x * self.tangent + p.y * self.lingual + p.z * self.crown * DVec3::Z);
                world.as_vec3().to_array()
            })
            .collect();
        (vertices, quads)
    }
}

// The original modifier targets a triangle count then joins surviving
// diagonal pairs. Its ratio is represented as a float before multiplication.
fn build(number: usize, jaws: Option<&neutral::Jaws>) -> (Surface, Vec<u32>) {
    let tooth = Tooth::layout(number);
    let (vertices, quads) = tooth.raw();
    let target = [
        15_200, 14_300, 18_100, 21_000, 20_700, 29_700, 27_500, 26_400,
    ][tooth.class - 1];
    let ratio = (f64::from(target) / (2 * quads.len()) as f64) as f32;
    let (mut mesh, ids) = crate::decimate::collapse_quads(vertices, quads, ratio, false);
    let frame = jaws.map_or(neutral::Frame::IDENTITY, |jaws| {
        jaws.tooth(tooth.upper, &mesh)
    });
    for v in &mut mesh.vertices {
        *v = frame.export(glam::Vec3::from(*v));
    }
    (mesh, ids)
}

/// Name, canonical surface in metres, and one source polygon ID per triangle.
pub type ToothMesh = (String, Surface, Vec<u32>);

fn arches(jaws: Option<&neutral::Jaws>) -> Vec<ToothMesh> {
    (1..=32)
        .map(|n| {
            let (mesh, ids) = build(n, jaws);
            (format!("Tooth {n:02}"), mesh, ids)
        })
        .collect()
}

/// Generate both arches before parenting, in Universal numbering order.
pub fn generate_with_polygons() -> Vec<ToothMesh> {
    arches(None)
}

/// Reproduce the neutral attachment to the cranium and mandible from the
/// nine-column rig export. Rounded rig landmarks can shift the final
/// position by a fraction of a micrometre relative to the original scene.
pub fn generate_with_polygons_and_axes(axes: &str) -> Result<Vec<ToothMesh>, String> {
    let jaws = neutral::Jaws::from_axes(axes)?;
    Ok(arches(Some(&jaws)))
}
