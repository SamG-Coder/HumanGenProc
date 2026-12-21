//! Keratin labels wrap around some digit tips. Find the labelled connected
//! components, then register each plate to its own distal cross-section.
use glam::{Vec2, Vec3};
use std::collections::BTreeSet;

struct Plate {
    centre: Vec3,
    x: Vec3,
    y: Vec3,
    extent: Vec2,
}

fn range(points: impl Iterator<Item = f32>) -> (f32, f32) {
    points.fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), d| {
        (lo.min(d), hi.max(d))
    })
}

impl Plate {
    fn fit(ids: &[usize], points: &[Vec3], links: &[Vec<usize>]) -> Option<Self> {
        let anchor = ids.iter().map(|&i| points[i]).sum::<Vec3>() / ids.len() as f32;
        let toe = anchor.y < 0.12;
        let thumb = anchor.x.abs() > 0.294;
        let distal = if toe { Vec3::Z } else { -Vec3::Y };
        // The thumb is opposed. On the other digits the transverse axis
        // must follow the end pad, not the diagonal of a keratin label.
        let dorsal = if toe {
            Vec3::Y
        } else if thumb {
            Vec3::new(anchor.x.signum() * 0.78, 0., -0.626)
        } else {
            -Vec3::Z
        };
        let lateral = dorsal.cross(distal).normalize();
        // Retain the digit topology in tight spaces. A spatial lookup
        // alone can mistake a neighbour for the end of this toe.
        let mut patch = BTreeSet::from_iter(ids.iter().copied());
        let mut frontier = ids.to_vec();
        for _ in 0..9 {
            let mut next = Vec::new();
            for i in frontier {
                for &j in &links[i] {
                    if (points[j] - anchor).length_squared() < 0.021_f32.powi(2) && patch.insert(j)
                    {
                        next.push(j);
                    }
                }
            }
            frontier = next;
        }
        let sample = || patch.iter().map(|&i| points[i] - anchor);
        let tip = sample().map(|p| p.dot(distal)).reduce(f32::max)?;
        let first = tip - if toe { 0.006 } else { 0.008 };
        let section = || sample().filter(|p| (p.dot(distal) - first).abs() < 0.00165);
        let (left, right) = range(section().map(|p| p.dot(lateral)));
        let width = right - left;
        if !(0.006..0.035).contains(&width) {
            return None;
        }
        let centre = 0.5 * (right + left);
        let rx = (width * if toe { 0.331 } else { 0.355 })
            .clamp(0.0031, if thumb { 0.0062 } else { 0.0084 });
        let ry = (rx * if toe { 0.79 } else { 1.15 }).clamp(0.00265, 0.0076);
        let end = tip - if toe { 0.00145 } else { 0.0021 };
        let mid = end - 0.91 * ry;
        let height = sample()
            .filter(|p| {
                (p.dot(lateral) - centre).abs() < rx * 0.66
                    && (p.dot(distal) - mid).abs() < ry * 0.63
            })
            .map(|p| p.dot(dorsal))
            .reduce(f32::max)?;
        let inclination = if toe { 0.48 } else { 0.35 };
        let y = (distal - inclination * dorsal).normalize();
        Some(Self {
            centre: anchor + lateral * centre + distal * mid + dorsal * (height - 0.001),
            x: lateral,
            y,
            extent: Vec2::new(rx, ry),
        })
    }

    fn sample(&self, p: Vec3) -> Option<f32> {
        let d = p - self.centre;
        if d.length_squared() > 0.014_f32.powi(2) || d.dot(self.y.cross(self.x)).abs() > 0.0047 {
            return None;
        }
        let mut uv = Vec2::new(d.dot(self.x), d.dot(self.y)) / self.extent;
        // The nail root is rounder, the distal cut is flatter. A small
        // curved setback keeps both lateral corners behind the leading edge.
        uv.x *= 1. - 0.048 * uv.y;
        uv.y += 0.087 * uv.x * uv.x;
        let power = if uv.y < 0. { 2.47 } else { 4.76 };
        let r = (uv.x.abs().powf(power) + uv.y.abs().powf(power)).powf(1. / power);
        let distance = (1. - r) * self.extent.min_element() * 1000.;
        if distance < -2. {
            return None;
        }
        // Magnitude stores signed millimetres to the plate boundary. Only
        // the tip has a free edge. The sides and root have a nail fold.
        Some(
            (4. + distance)
                * if uv.y > 0.65 && uv.x.abs() < 0.97 {
                    -1.
                } else {
                    1.
                },
        )
    }
}

pub(super) struct Plates(Vec<Plate>);

impl Plates {
    pub fn new(points: &[Vec3], vertices: &[[f32; 12]], indices: &[u32]) -> Self {
        let mut links = vec![Vec::new(); points.len()];
        let mut labels = vec![false; points.len()];
        for face in indices.chunks_exact(3) {
            let [a, b, c] = [face[0], face[1], face[2]].map(|i| i as usize);
            for (i, j) in [(a, b), (b, c), (c, a)] {
                let p = points[i];
                if (p.y < 0.12 && p.z > 0.11) || ((0.61..0.80).contains(&p.y) && p.x.abs() > 0.18) {
                    links[i].push(j);
                    labels[i] = vertices[i][7] > 0.88;
                }
            }
        }
        let mut plates = Vec::new();
        for start in 0..points.len() {
            if !labels[start] {
                continue;
            }
            let mut stack = vec![start];
            labels[start] = false;
            let mut group = Vec::new();
            while let Some(i) = stack.pop() {
                group.push(i);
                for &j in &links[i] {
                    if std::mem::take(&mut labels[j]) {
                        stack.push(j);
                    }
                }
            }
            if group.len() >= 8
                && let Some(plate) = Plate::fit(&group, points, &links)
            {
                plates.push(plate);
            }
        }
        Self(plates)
    }

    pub fn project(&self, samples: &mut [[f32; 4]]) {
        for sample in samples.iter_mut().filter(|s| s[3] > 0.) {
            let p = Vec3::new(sample[0], sample[1], sample[2]);
            if ((p.y < 0.12 && p.z > 0.13) || (0.63..0.76).contains(&p.y))
                && let Some(value) = self.0.iter().find_map(|plate| plate.sample(p))
            {
                sample[3] = value;
            }
        }
    }
}
