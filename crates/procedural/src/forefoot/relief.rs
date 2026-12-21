//! Secondary sculpting on the evaluated surface, in the study frame.

use super::{Bone, Kind::*, g};
use crate::sampling::Rng;
use glam::{Vec2, Vec3};
use std::f64::consts::{PI, TAU};

struct Depression {
    alpha: f64,
    along: f64,
    radius: f64,
    width: f64,
}

impl Bone {
    fn depressions(&self, length: f64) -> Vec<Depression> {
        let mut rng = Rng::seed(500 * self.ray as u64 + length as u64);
        let met = self.kind == Metatarsal;
        (0..if met { 39 } else { 24 })
            .map(|_| {
                let alpha = -PI + TAU * rng.random();
                let along = [0.11, 0.18, 0.78, 0.84][rng.choice(4)] + (-0.04 + 0.08 * rng.random());
                let radius = (0.28 + (0.68 - 0.28) * rng.random()) * if met { 1. } else { 0.66 };
                let width = if along < 0.5 {
                    self.base[0]
                } else {
                    self.head[0]
                };
                Depression {
                    alpha,
                    along,
                    radius,
                    width,
                }
            })
            .collect()
    }

    pub(super) fn apply_relief(&self, points: &mut [Vec3], mask: &[f64]) {
        let met = self.kind == Metatarsal;
        let delta = self.end - self.start;
        let l = delta.length();
        let pits = self.depressions(l);
        let phase = 0.81 * self.ray as f64 + 0.22 * l;
        for (p, &protection) in points.iter_mut().zip(mask) {
            if protection >= 0.5 {
                continue;
            }
            let t = (f64::from(p.y) - self.start.y) / delta.y;
            let x = f64::from(p.x);
            let xx = x - self.start.x - t * delta.x;
            let zz = f64::from(p.z)
                - self.start.z
                - t * delta.z
                - (PI * t).sin() * if met { 2.4 } else { 0.76 };
            let u = zz.atan2(xx);
            let (q, c) = u.sin_cos();
            let active = ((t - 0.014) / 0.044).clamp(0., 1.) * ((0.948 - t) / 0.052).clamp(0., 1.);
            let patch =
                (g(t - 0.123, 0.095) + g(t - if met { 0.825 } else { 0.766 }, 0.075)) * active;
            let length = t * l;
            let waves = (7. * u + phase + 0.44 * length).sin() * (3. * u - 0.76 * length).cos()
                + 0.73 * (5. * u + 0.21 * length).sin() * (11. * u - 0.6 * length).sin();
            let fiber = (17. * u + 0.11 * length + phase).sin() * (6. * u + 0.05 * length).cos()
                + 0.37 * (29. * u - 0.24 * length).sin();
            let mut coat = if met { 0.17 } else { 0.10 } * (patch * waves + active * 0.5 * fiber);
            coat += active
                * if met { 0.18 } else { 0.12 }
                * ((6. * u + phase + 0.08 * length).sin() + 0.52 * (9. * u - 0.32 * length).cos());
            if active > 0. {
                for pit in &pits {
                    let dz = (t - pit.along) * l;
                    // At w >= 360 even the broader Gaussian is smaller than
                    // one f32 subnormal. |dz| > 25 radii suffices by itself.
                    if dz.abs() > 25. * pit.radius {
                        continue;
                    }
                    // atan2(sin(theta),cos(theta)) over one turn either side.
                    let mut angle = pit.alpha - u;
                    if angle > PI {
                        angle -= TAU
                    }
                    if angle < -PI {
                        angle += TAU
                    }
                    let da = angle * pit.width;
                    let radius = pit.radius;
                    let w = (dz / (radius * 1.3)).powi(2) + ((da - 0.17 * dz) / radius).powi(2);
                    if w < 360. {
                        coat += active * radius * (-0.63 * (-w).exp() + 0.11 * (-0.30 * w).exp());
                    }
                }
            }
            if met {
                let edge = 0.892 + 0.022 * (u * 4. + phase).sin();
                coat += (0.48 * g(t - edge, 0.016) - 0.31 * g(t - edge + 0.038, 0.028)) * q.max(0.);
                if self.ray == 3 {
                    coat *= 1. - g(t - 0.61, 0.09) * (-c).max(0.)
                }
            } else {
                coat += 0.17 * patch * (4. * u + phase + t * 6.).sin();
                if self.kind == Distal {
                    coat += active * 0.23 * g(t - 0.84, 0.085) * (7. * u + phase).cos();
                } else {
                    coat -= 0.39 * g(t - 0.85, 0.05) * c.powi(6);
                }
            }
            coat *=
                (1. - 2. * protection).clamp(0., 1.) * ((xx.hypot(zz) - 1.65) / 1.25).clamp(0., 1.);
            p.x = (x + coat * c) as f32;
            p.z = (f64::from(p.z) + coat * q) as f32;
        }
    }

    // Local registration to the five study landmarks, followed by shoulder
    // height equalization. Diameter 5.94 mm, 28.38 mm from the distal end.
    pub(super) fn growth(&self, points: &mut [Vec3]) {
        let start = self.start.as_vec3();
        let axis = (self.end.as_vec3() - start).normalize();
        let up = Vec3::X.cross(-axis).normalize();
        let mut medial = up.cross(axis).normalize();
        if medial.x > 0. {
            medial = -medial
        }
        let distal = points
            .iter()
            .map(|p| p.dot(axis))
            .fold(f32::NEG_INFINITY, f32::max);
        let centre = start + axis * (distal - 28.38 - start.dot(axis)) + up * 2.7;
        let uv = |p: Vec3| {
            let d = p - centre;
            Vec2::new(d.dot(axis), d.dot(up))
        };
        let subset: Vec<_> = points
            .iter()
            .enumerate()
            .filter_map(|(i, &p)| {
                ((p - centre).dot(medial) > 0.15 && uv(p).length() < 3.7).then_some(i)
            })
            .collect();
        let targets = [-Vec2::X, Vec2::X, Vec2::Y, -Vec2::Y, Vec2::ZERO];
        let landmarks = targets.map(|direction| {
            let target = direction * 2.97;
            let distance = |i: usize| uv(points[i]).distance_squared(target);
            let &index = subset
                .iter()
                .min_by(|&&a, &&b| distance(a).total_cmp(&distance(b)))
                .unwrap();
            let origin = points[index];
            let diff = target - uv(origin);
            let shift = axis * diff.x + up * diff.y;
            for &i in &subset {
                let p = &mut points[i];
                *p += shift * g(f64::from(p.distance(origin)), 0.58) as f32;
            }
            index
        });
        for (a, b) in [(1, 0), (2, 3)] {
            let a = points[landmarks[a]];
            let b = points[landmarks[b]];
            let gap = (a - b).dot(medial) * 0.5;
            for &i in &subset {
                let p = &mut points[i];
                let scale = g(f64::from(p.distance(b)), 0.70) - g(f64::from(p.distance(a)), 0.70);
                *p += medial * gap * scale as f32;
            }
        }
        for &i in &subset {
            let r = f64::from(uv(points[i]).length()) / 2.97;
            if r <= 0.9999 {
                points[i] += medial * (2.4 * (1. - r * r).max(0.).powf(1.15)) as f32;
            }
        }
    }
}
