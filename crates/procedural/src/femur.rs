//! PSN 511 femora. Each side uses its own scalar field, surface net,
//! simplification, relief and two transverse calibration passes.
//! Coordinates are in study millimetres until the final axis conversion.

use crate::{Surface, decimate, transverse, voxel};
use glam::Vec3;

mod left;
mod net;
mod right;
mod sculpt;

#[cfg(test)]
mod tests;

const LEFT: &str = "Femur - left";
const RIGHT: &str = "Femur - right";

fn gaussian(x: f64) -> f64 {
    (-x * x).exp()
}
fn g(x: f32) -> f32 {
    crate::field_math::exp(-x * x)
}
fn smooth(u: f32) -> f32 {
    let t = u.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn standing(points: &mut [[f32; 3]], sign: f32, ratios: &[[f64; 3]], widths: &[[f64; 2]; 5]) {
    transverse::baseline(points, ratios);
    for [x, y, z] in &mut *points {
        let shift = (24. - 30. * smooth((*z - 475.) / 405.)) * (1. - smooth((*z - 805.) / 75.));
        let d = ((*x * sign - 88.).powi(2) + y.powi(2) + (*z - 907.).powi(2)).sqrt();
        let lower = 6. * smooth((d - 23.) / 19.) * smooth((*z - 803.) / 61.);
        *x += sign * shift;
        *z -= lower;
    }
    transverse::calibrate(points, widths);
}

// PSN511-motion/motion/prepare.py merges a single 56-micron seam. Locate
// its four incident faces directly on the generated right femur.
fn weld_seam(surface: &mut Surface) {
    let vertices = &mut surface.vertices;
    let mut seam = None;
    let mut count = 0;
    for &[a, b, c] in &surface.triangles {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let d = Vec3::from(vertices[u as usize]) - Vec3::from(vertices[v as usize]);
            if d.length_squared() < 0.06_f32.powi(2) {
                let edge = [u.min(v), u.max(v)];
                assert_eq!(*seam.get_or_insert(edge), edge);
                count += 1;
            }
        }
    }
    assert_eq!(count, 4, "expected one four-face seam");
    let [keep, drop] = seam.unwrap();
    let midpoint =
        (Vec3::from(vertices[keep as usize]) + Vec3::from(vertices[drop as usize])) * 0.5;
    vertices[keep as usize] = midpoint.to_array();
    vertices.remove(drop as usize);
    surface.triangles.retain_mut(|face| {
        for i in &mut *face {
            if *i == drop {
                *i = keep;
            } else if *i > drop {
                *i -= 1;
            }
        }
        let [a, b, c] = *face;
        a != b && b != c && c != a
    });
}

fn canonical(surface: &mut Surface) {
    for v in &mut surface.vertices {
        let [x, y, z] = *v;
        *v = [x, z, -y].map(|c| (f64::from(c) / 1000.) as f32);
    }
}

fn simplify_left() -> (Surface, Vec<u32>) {
    let net = left::net();
    let ratio = (75_000. / net.quads.len() as f64) as f32;
    decimate::collapse_quads(net.vertices, net.quads, ratio, false)
}

fn build_left() -> (Surface, Vec<u32>) {
    let (mut surface, ids) = simplify_left();
    sculpt::left(&mut surface, &ids);
    standing(
        &mut surface.vertices,
        1.,
        &[
            [20., 0.08446, 0.07465],
            [30., 0.07436, 0.06684],
            [40., 0.06728, 0.06519],
            [50., 0.06766, 0.06329],
            [60., 0.06766, 0.06499],
            [70., 0.07011, 0.07149],
            [80., 0.07956, 0.08846],
        ],
        &[
            [39.56, 34.14],
            [35.79, 31.84],
            [36., 31.35],
            [36., 31.61],
            [37.3, 33.28],
        ],
    );
    canonical(&mut surface);
    (surface, ids)
}

fn build_right() -> (Surface, Vec<u32>) {
    let mut net = right::net();
    let edges = voxel::edges(&net.quads);
    voxel::smooth(&mut net.vertices, &edges, 0.57, 5);
    sculpt::right(&mut net.vertices, &net.quads);
    voxel::smooth(&mut net.vertices, &edges, 0.29, 2);
    let ratio = (44_000. / net.quads.len() as f64) as f32;
    let (mut surface, _) =
        decimate::collapse_quads_with_edges(net.vertices, net.quads, edges, ratio, true);
    standing(
        &mut surface.vertices,
        -1.,
        &[
            [30., 0.06076, 0.06439],
            [40., 0.06338, 0.0629],
            [50., 0.06281, 0.06287],
            [60., 0.06239, 0.0639],
            [70., 0.06352, 0.07009],
            [80., 0.0769, 0.09079],
        ],
        &[
            [30.99, 29.38],
            [32.33, 29.77],
            [32.03, 29.69],
            [31.82, 29.58],
            [32.39, 30.85],
        ],
    );
    weld_seam(&mut surface);
    canonical(&mut surface);
    let ids = (0..surface.triangles.len() as u32).collect();
    (surface, ids)
}

/// Build both surfaces in canonical metres with one polygon ID per
/// output triangle. The left side retains rejoined quads.
pub fn generate_with_polygons() -> Vec<(String, Surface, Vec<u32>)> {
    let (left, polygons) = build_left();
    let (right, triangles) = build_right();
    vec![
        (LEFT.to_owned(), left, polygons),
        (RIGHT.to_owned(), right, triangles),
    ]
}

/// Generate both surfaces when source polygon IDs are unnecessary.
pub fn generate() -> Vec<(String, Surface)> {
    generate_with_polygons()
        .into_iter()
        .map(|(name, surface, _)| (name, surface))
        .collect()
}

/// Recover the source polygon IDs. Prefer [generate_with_polygons] when
/// possible to avoid repeating the left side's quadric simplification.
pub fn polygon_ids(name: &str, surface: &Surface) -> Vec<u32> {
    match name {
        LEFT => {
            let ids = simplify_left().1;
            assert_eq!(ids.len(), surface.triangles.len());
            ids
        }
        RIGHT => (0..surface.triangles.len() as u32).collect(),
        _ => panic!("unknown femur {name}"),
    }
}
