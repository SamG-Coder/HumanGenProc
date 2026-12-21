//! Follow the three open borders of the protected skin. Only the connected
//! strips at the elastic and hems participate (a hand may cross the hip).
use glam::{Vec2, Vec3, Vec3Swizzles};
use human_assembly::Mesh;
use std::f32::consts::TAU;

const N: usize = 96;
// Relative to the lower guard plane. Both cuts cross complete thigh rings.
pub(super) const LOW: f32 = -0.014;
pub(super) const HIGH: f32 = -0.001;

// Union only adjacent triangles within the three fitting strips. Finding
// components this way avoids rebuilding the entire skin's adjacency lists.
fn root(parent: &mut [u32], mut v: u32) -> u32 {
    while parent[v as usize] != v {
        let next = parent[v as usize];
        parent[v as usize] = parent[next as usize];
        v = parent[v as usize];
    }
    v
}

pub(super) struct Contour {
    pub centre: Vec2,
    radii: [f32; N],
}

impl Contour {
    // Fit supporting lines to the skin, then intersect polar rays with
    // the envelope. The knit bridges small depressions in the source rim.
    pub(super) fn new(points: &[Vec3], low: f32, high: f32) -> Result<Self, String> {
        let samples: Vec<_> = points
            .iter()
            .filter(|p| (low..high).contains(&p.y))
            .map(|p| p.xz())
            .collect();
        if samples.len() < 50 {
            return Err("Incomplete garment fitting strip".into());
        }
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = -lo;
        for &p in &samples {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let centre = (lo + hi) * 0.5;
        let axis: [Vec2; N] = std::array::from_fn(|i| {
            let (x, z) = (TAU * i as f32 / N as f32).sin_cos();
            Vec2::new(x, z)
        });
        let support = axis.map(|dir| {
            samples
                .iter()
                .map(|&p| dir.dot(p - centre))
                .fold(0., f32::max)
        });
        let raw = axis.map(|ray| {
            axis.iter()
                .zip(support.iter())
                .filter_map(|(&dir, &d)| {
                    let dot = dir.dot(ray);
                    (dot > 0.1).then(|| d / dot)
                })
                .fold(f32::INFINITY, f32::min)
        });
        let radii = std::array::from_fn(|i| {
            let at = |j| raw[(i + N + j) % N];
            (at(N - 2) + 4. * at(N - 1) + 6. * at(0) + 4. * at(1) + at(2)) / 16.
        });
        if !radii.iter().all(|r| (0.032..0.26).contains(r)) {
            return Err("Unsupported garment contour".into());
        }
        Ok(Self { centre, radii })
    }

    pub fn point(&self, angle: f32) -> Vec2 {
        let u = angle.rem_euclid(TAU) * N as f32 / TAU;
        let i = u as usize;
        let r = self.radii[i % N];
        let (x, z) = angle.sin_cos();
        self.centre + Vec2::new(x, z) * (r + (self.radii[(i + 1) % N] - r) * u.fract())
    }
}

pub(super) struct Fit {
    pub band: Contour,
    pub waist: Contour,
    pub legs: [[Contour; 2]; 2],
    pub tilted: bool,
    pub lo: Vec3,
    pub hi: Vec3,
}

// An envelope of every point near a cuff would flare away from a tapering
// thigh. Intersect its triangle edges with two planes instead. The difference
// between their contours gives the local slope at each point of the opening.
fn sections(skin: &Mesh, parent: &mut [u32], plane: f32) -> Result<[[Contour; 2]; 2], String> {
    let mut rings: [[Vec<Vec3>; 2]; 2] = Default::default();
    let ids = [8263, 24898].map(|i| root(parent, i));
    for &tri in &skin.triangles {
        let id = tri[0] as usize;
        if parent[id] == u32::MAX || skin.vertices[id][1] > plane + 0.020 {
            continue;
        }
        let component = root(parent, tri[0]);
        let Some(leg) = ids.iter().position(|&r| r == component) else {
            continue;
        };
        let [a, b, c] = tri.map(|i| Vec3::from(skin.vertices[i as usize]));
        for (ring, offset) in rings[leg].iter_mut().zip([LOW, HIGH]) {
            let y = plane + offset;
            for (p, q) in [(a, b), (b, c), (c, a)] {
                if p.y <= y && q.y > y {
                    ring.push(p.lerp(q, (y - p.y) / (q.y - p.y)));
                }
            }
        }
    }
    let fit = |[a, b]: &[Vec<Vec3>; 2]| -> Result<_, String> {
        Ok([
            Contour::new(a, plane - 0.02, plane)?,
            Contour::new(b, plane - 0.02, plane)?,
        ])
    };
    Ok([fit(&rings[0])?, fit(&rings[1])?])
}

impl Fit {
    pub fn measure(skin: &Mesh, lo: Vec3, hi: Vec3) -> Result<Self, String> {
        if skin.vertices.len() != 134_709 || !(0.28..0.52).contains(&(hi.y - lo.y)) {
            return Err("Unknown garment topology or dimensions".into());
        }
        const OUT: u32 = u32::MAX;
        let mut parent: Vec<_> = skin
            .vertices
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let near = (lo.y - 0.028..lo.y + 0.110).contains(&p[1])
                    || (hi.y - 0.090..hi.y + 0.034).contains(&p[1]);
                if near { i as u32 } else { OUT }
            })
            .collect();
        // Interior edges cancel in pairs. Nonzero entries mark open rims.
        let mut marks = vec![0; skin.vertices.len()];
        for &[a, b, c] in &skin.triangles {
            marks[a as usize] ^= b ^ c;
            marks[b as usize] ^= a ^ c;
            marks[c as usize] ^= a ^ b;
            if [a, b, c].iter().all(|&i| parent[i as usize] != OUT) {
                let [x, y, z] = [a, b, c].map(|i| root(&mut parent, i));
                let id = x.min(y).min(z);
                parent[x as usize] = id;
                parent[y as usize] = id;
                parent[z as usize] = id;
            }
        }
        let mut strip = |seed: u32, count: usize| -> Result<Vec<Vec3>, String> {
            if parent[seed as usize] == OUT {
                return Err("Missing garment edge".into());
            }
            let id = root(&mut parent, seed);
            let mut points = Vec::new();
            let mut boundary = 0;
            for (i, &p) in skin.vertices.iter().enumerate() {
                if parent[i] != OUT && root(&mut parent, i as u32) == id {
                    points.push(Vec3::from(p));
                    boundary += usize::from(marks[i] != 0);
                }
            }
            if boundary != count {
                return Err("Unsupported clothing boundary".into());
            }
            Ok(points)
        };
        let top = strip(8068, 214)?;
        let left = strip(8263, 97)?;
        let right = strip(24898, 102)?;
        let tilted = left.iter().chain(&right).any(|p| p.y > lo.y + 0.03);
        let legs = if tilted {
            // In already posed captures, the folded knee can cross a
            // horizontal cutting plane. Fit both visible bands conservatively.
            let cuff = |points: &[Vec3]| -> Result<_, String> {
                Ok([
                    Contour::new(points, lo.y - 0.015, lo.y + 0.006)?,
                    Contour::new(points, lo.y + 0.002, lo.y + 0.027)?,
                ])
            };
            [cuff(&left)?, cuff(&right)?]
        } else {
            sections(skin, &mut parent, lo.y)?
        };
        Ok(Self {
            band: Contour::new(&top, hi.y - 0.004, hi.y + 0.020)?,
            waist: Contour::new(&top, hi.y - 0.044, hi.y + 0.004)?,
            legs,
            tilted,
            lo,
            hi,
        })
    }
}
