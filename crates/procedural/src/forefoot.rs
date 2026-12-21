//! PSN511/model/forefoot.py. Independent radial sections for each ray,
//! a Catmull-Clark limit surface, periosteal relief and the left M3 lesion.
//! All shaping takes place in the study frame in millimetres.

mod profile;
mod relief;
mod subdivision;
#[cfg(test)]
mod tests;

use crate::Surface;
use glam::{DVec3, Vec3};
use subdivision::Quad;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Metatarsal,
    Proximal,
    Middle,
    Distal,
}

use Kind::*;

struct Bone {
    kind: Kind,
    ray: usize,
    start: DVec3,
    end: DVec3,
    base: [f64; 2],
    shaft: [f64; 2],
    head: [f64; 2],
}

impl Bone {
    fn lesion(&self, left: bool) -> bool {
        self.kind == Metatarsal && self.ray == 3 && left
    }

    fn sculpt(&self, n: usize, left: bool) -> (Vec<Vec3>, Vec<Quad>) {
        let points = self.sections(n, left);
        let (mut coords, mask, quads) = subdivision::refine(&points, n);
        self.apply_relief(&mut coords, &mask);
        if self.lesion(left) {
            self.growth(&mut coords);
        }
        (coords, quads)
    }

    fn pair(&self) -> [(String, Surface); 2] {
        let label = match self.kind {
            Metatarsal => "Metatarsal",
            Proximal => "proximal foot phalanx",
            Middle => "middle foot phalanx",
            Distal => "distal foot phalanx",
        };
        let n = if self.kind == Metatarsal { 56 } else { 40 };
        let surface = |coords: &[Vec3], quads: &[Quad], side: &str, sign: f32| {
            let name = format!("{label} {} - {side}", self.ray);
            let triangles = subdivision::triangulate(coords, quads);
            let vertices = coords
                .iter()
                .map(|p| {
                    // PSN511/adjust.py translates the foot outwards for standing.
                    let x = sign * (p.x + 24.);
                    [x, p.z, -p.y].map(|v| (f64::from(v) / 1000.) as f32)
                })
                .collect();
            (
                name,
                Surface {
                    vertices,
                    triangles,
                },
            )
        };
        // The other seventeen pairs use identical sections and seeded
        // impressions. Reflect them only after sculpting the surface.
        let (mut coords, mut quads) = self.sculpt(n, true);
        let left = surface(&coords, &quads, "left", 1.);
        if self.kind == Metatarsal && matches!(self.ray, 3 | 4) {
            (coords, quads) = self.sculpt(n, false);
        }
        subdivision::reflect_winding(&mut quads, n);
        let right = surface(&coords, &quads, "right", -1.);
        [left, right]
    }
}

fn g(x: f64, w: f64) -> f64 {
    (-(x / w).powi(2)).exp()
}

/// Construct all 10 metatarsals and 28 toe phalanges in canonical metres.
pub fn generate() -> Vec<(String, Surface)> {
    let mut bones = Vec::with_capacity(38);
    let mut right = Vec::with_capacity(19);
    let mut add = |bone: Bone| {
        let [l, r] = bone.pair();
        bones.push(l);
        right.push(r);
    };
    let bases = [
        [38., -81., 39.],
        [55., -69., 44.],
        [69., -71., 38.],
        [82., -66., 30.],
        [96., -61., 21.],
    ];
    let ends = [
        [38., -139., 14.],
        [60., -144., 11.],
        [77., -138., 10.],
        [94., -130., 9.6],
        [110., -119., 9.],
    ];
    for j in 0..5 {
        let ray = j + 1;
        let mut end = DVec3::from_array(ends[j]);
        add(Bone {
            kind: Metatarsal,
            ray,
            start: DVec3::from_array(bases[j]),
            end,
            base: [[8.5, 12.4], [5.7, 9.8], [5.6, 9.4], [5.7, 7.9], [7.3, 6.7]][j],
            shaft: [
                [6.9, 7.9],
                [3.65, 4.6],
                [3.35, 4.35],
                [3.4, 4.1],
                [3.75, 4.],
            ][j],
            head: [
                [11., 11.4],
                [7.1, 8.5],
                [6.8, 7.9],
                [6.65, 7.4],
                [6.5, 6.85],
            ][j],
        });
        for (kind, len, height) in [
            (Proximal, [31., 26., 24., 21., 17.][j], 10.),
            (Middle, [0., 14., 12., 10., 8.][j], 7.2),
            (Distal, [23., 15., 14., 13., 12.][j], 5.6),
        ] {
            if len == 0. {
                continue;
            }
            let proximal = kind == Proximal;
            let start = end - DVec3::Y * if proximal { 1.95 } else { 1.08 };
            end = DVec3::new(
                start.x + len * [0.08, 0.10, 0.065, 0.015, -0.11][j],
                start.y - len,
                height + if j == 0 { 2.1 } else { -0.42 * j as f64 },
            );
            let w = if proximal {
                [10.6, 6.8, 6.3, 5.95, 5.65]
            } else {
                [8.45, 5.02, 4.8, 4.55, 4.45]
            }[j];
            add(Bone {
                kind,
                ray,
                start,
                end,
                base: [w, w * 0.78],
                shaft: [w * if proximal { 0.54 } else { 0.67 }, w * 0.47],
                head: if kind == Distal {
                    [w * 0.89, w * 0.35]
                } else {
                    [w * 0.77, w * 0.61]
                },
            });
        }
    }
    bones.extend(right);
    bones
}
