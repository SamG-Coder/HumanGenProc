//! PSN511 standing clavicles. The two shafts, their attachment scars, and
//! their articular caps are independently parameterised in LC.py and RC.py.
//! Neither bone occurs in either of the calibration tables used by adjust.py.

use crate::Surface;
use glam::Vec3;

mod left;
mod right;

/// Generate both clavicles in assembly coordinates from anatomical stations.
pub fn generate() -> Vec<(String, Surface)> {
    vec![
        ("Clavicle - left".into(), left::generate()),
        ("Clavicle - right".into(), right::generate()),
    ]
}

/// Map each triangle from [generate] to its original polygon. The left
/// builder appends both pole fans at the end. The right builder emits
/// each longitudinal strip between two separate pole triangles.
pub fn polygon_ids(name: &str, surface: &Surface) -> Vec<u32> {
    let count = surface.triangles.len() as u32;
    if name == "Clavicle - left" {
        let caps = 2 * left::N;
        let quads = (count - caps) / 2;
        return (0..quads)
            .flat_map(|id| [id, id])
            .chain(quads..quads + caps)
            .collect();
    }
    assert_eq!(name, "Clavicle - right");
    let strip = count / (2 * right::N) + 1;
    let mut ids = Vec::with_capacity(surface.triangles.len());
    for j in 0..right::N {
        let first = j * strip;
        let last = first + strip - 1;
        ids.push(first);
        ids.extend((first + 1..last).flat_map(|id| [id, id]));
        ids.push(last);
    }
    ids
}

fn canonical(x: f64, y: f64, z: f64) -> [f32; 3] {
    // Mesh coordinates enter Blender at f32 precision in millimetres.
    [x, z, -y].map(|value| (f64::from(value as f32) / 1000.) as f32)
}

fn bell(x: f64, width: f64) -> f64 {
    (-(x / width).powi(2)).exp()
}

fn ridge(angle: f64, width: f64) -> f64 {
    (-2. * (1. - angle.cos()) / (width * width)).exp()
}

// Both source scripts use bl_shape.loft with elliptical sections. They
// consume only the mean centre and half-ranges. A full turn sampled at
// multiples of 4 contains all cardinal points, so we can evaluate these
// quantities directly. Station X is linear. The remaining columns use
// monotone cubic Hermite interpolation with endpoint secant slopes.
pub(crate) fn loft<const D: usize>(keys: &[[f64; D]], step: usize, steps: usize) -> [f64; 5] {
    let i = (step / steps).min(keys.len() - 2);
    let p = (step - i * steps) as f64 / steps as f64;
    let width = |i: usize| keys[i + 1][0] - keys[i][0];
    let h = width(i);
    std::array::from_fn(|j| {
        let a = keys[i][j];
        let b = keys[i + 1][j];
        if j == 0 {
            return a + p * h;
        }
        let secant = |i: usize| (keys[i + 1][j] - keys[i][j]) / width(i);
        let slope = |k: usize| {
            if k == 0 {
                return secant(0);
            }
            if k == keys.len() - 1 {
                return secant(k - 1);
            }
            let (l, r) = (secant(k - 1), secant(k));
            if l * r <= 0. {
                return 0.;
            }
            let w1 = width(k - 1) + 2. * width(k);
            let w2 = 2. * width(k - 1) + width(k);
            (w1 + w2) / (w1 / l + w2 / r)
        };
        let q = 1. - p;
        (1. + 2. * p) * q * q * a
            + (1. + 2. * q) * p * p * b
            + h * p * q * (q * slope(i) - p * slope(i + 1))
    })
}

// Match Blender's loop-triangle split. A folded quad near the acromial
// cap needs the other diagonal to keep the triangle normals consistent.
fn quad(mesh: &mut Surface, indices: [u32; 4]) {
    let [a, b, c, d] = indices.map(|i| Vec3::from_array(mesh.vertices[i as usize]));
    let [i, j, k, l] = indices;
    if (b - a).cross(c - a).dot((c - a).cross(d - a)) < 0. {
        mesh.triangles.extend([[i, j, l], [j, k, l]]);
    } else {
        mesh.triangles.extend([[i, j, k], [i, k, l]]);
    }
}

#[cfg(test)]
mod tests;
