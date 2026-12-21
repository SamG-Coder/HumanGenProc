//! Opaque boxer briefs. One continuous yoke branches into two legs at a
//! shared curved gusset. The three openings are closed even in layer isolation.
//! All dimensions are in metres unless otherwise indicated.
mod fit;
mod pattern;
#[cfg(test)]
mod tests;

use super::{Batch, vertex};
use fit::Fit;
use glam::{Vec2, Vec3, Vec3Swizzles};
use human_assembly::Assembly;
use pattern::{V_JOIN, finish, height, panel};
use std::f32::consts::{PI, TAU};

// Preserve the live buffer inventory expected by the verified static bakes.
const ARC: usize = 68;
const CIRCLE: usize = 92;
const ROWS: usize = 80;
const SEAT: usize = 50;
const LEG: usize = (ROWS - SEAT) * CIRCLE;
const JOIN: usize = 2 * LEG;
const CAPS: usize = JOIN + 2 * ARC * (SEAT + 1) + CIRCLE - ARC - 1;

fn smooth(k: f32) -> f32 {
    let t = k.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn spline(a: Vec2, b: Vec2, ma: Vec2, mb: Vec2, t: f32) -> Vec2 {
    a.lerp(b, smooth(t)) + (ma * (1. - t) - mb * t) * (t * (1. - t))
}

fn xyz(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

impl Fit {
    fn saddle(&self, leg: usize, u: f32) -> Vec3 {
        let (s, c) = (u * PI).sin_cos();
        let side = if leg == 0 { -1. } else { 1. };
        let half = (self.hi - self.lo) * 0.5;
        let center = (self.hi + self.lo) * 0.5;
        let rise = self.hi.y - (self.hi.y - self.lo.y) * 0.61;
        let swing = (self.legs[leg][1].centre - self.legs[1 - leg][1].centre).y * 0.5;
        let width = half.x - 0.010;
        let reach = half.z * if c > 0. { 0.75 } else { 0.84 };
        // Keep the front uninterrupted, with a round turn into each leg.
        let curve = reach * (1. + 0.31 * s * s) - 0.033 * (-10. * s * s).exp();
        Vec3::new(
            center.x + side * width * s * (1. + 0.10 * c * c),
            rise + 0.006 * s * s,
            center.z + c * curve + 0.63 * swing * s,
        )
    }

    fn point(&self, leg: usize, i: usize, j: usize) -> Stitch {
        let sign = if leg == 0 { -1. } else { 1. };
        let v = height(j);
        let u = panel(i, v);
        let inner = i > ARC;
        let (s, c) = (PI * u).sin_cos();
        let outward = Vec2::new(sign * s, c);
        let gusset = if inner {
            let mut p = self.saddle(leg, 1.).lerp(self.saddle(leg, 0.), 1. - u);
            p.y -= 0.016 * s;
            p
        } else {
            self.saddle(leg, u)
        };
        let join = gusset.xz();
        let t = ((v - V_JOIN) / (1. - V_JOIN)).max(0.);
        // Draw the long front lines around the thigh into the inseam.
        let turn = PI * (CIRCLE - ARC) as f32 / CIRCLE as f32;
        let theta = if inner {
            1.5 * PI + (1. - 2. * u) * (turn - 0.49)
        } else {
            PI * 0.5 + (u - 0.5) * TAU * ARC as f32 / CIRCLE as f32 - 0.49 * c.powi(3)
        };
        let (sx, cz) = theta.sin_cos();
        let radial = Vec2::new(sign * sx, cz);
        let [rim, thigh] = self.legs[leg]
            .each_ref()
            .map(|shape| shape.point(sign * theta));
        // In the captured strides the knee on the advancing leg is
        // raised. Leave extra clearance where the fabric turns inside.
        let bottom = self.lo.y - 0.006 + 0.007 * sx + 0.003 * cz;
        let slope = (thigh - rim) / (fit::HIGH - fit::LOW);
        let hem = if self.tilted {
            rim + radial * (0.0059 + 0.005 * (-sx).max(0.).powi(2))
        } else {
            rim + slope * (bottom - self.lo.y - fit::LOW) + radial * 0.0019
        };
        let top = self.hi.y + 0.009 - 0.006 * c + 0.005 * s * s;
        let waist = self.waist.point(sign * PI * u) + outward * 0.004;
        let half = (self.hi - self.lo).xz() * 0.5;
        let centre = (self.hi + self.lo).xz() * 0.5;
        let hip = centre
            + Vec2::new(
                sign * s * (half.x - 0.006) * (1. + 0.085 * c * c),
                c * (half.y * (1. - 0.102 * c.max(0.))) * (1. + 0.19 * s * s),
            );
        let hip_tangent = (join - waist) * 0.25;
        let tangent = (hem - hip) * Vec2::new(0.42 * s, 0.68);
        let (mut position, y) = if j <= SEAT {
            let xz = if v < 0.108 {
                let belt = self.band.point(sign * PI * u) + outward * 0.003;
                belt.lerp(waist, smooth(v / 0.097))
            } else if v < 0.35 {
                spline(
                    waist,
                    hip,
                    (hip - waist) * 0.45,
                    hip_tangent,
                    (v - 0.108) / 0.242,
                )
            } else {
                spline(
                    hip,
                    join,
                    hip_tangent,
                    tangent,
                    (v - 0.35) / (V_JOIN - 0.35),
                )
            };
            (
                if inner { join } else { xz },
                top + (gusset.y - top) * v / V_JOIN,
            )
        } else {
            // Continue the front and back depth tangents into the
            // gusset. Dropping to zero here folds both inner edges back
            // over the adjacent column when the thigh moves forward.
            let upper = if inner {
                Vec2::new(0., tangent.y)
            } else {
                tangent
            } * 1.52;
            let y = gusset.y + (bottom - gusset.y) * t;
            if self.tilted {
                let d = y - self.lo.y;
                let xz = spline(join, hem, upper, (hem - join) * 0.82, t);
                let cuff = hem + (thigh - rim) * smooth((d + 0.004) / 0.014);
                let pin = 1. - smooth((d - 0.017) / 0.052);
                (xz.lerp(cuff, pin), y)
            } else {
                (spline(join, hem, upper, slope * (bottom - gusset.y), t), y)
            }
        };

        // Short diagonal ripples dissipate away from the leg fold. Keep
        // the edge roll, belt, hems and shared seam free of tension noise.
        let (color, rough, relief) = finish(i, j);
        let tension = if inner {
            0.
        } else {
            let fold = (v - 0.62 + 0.41 * u + 0.016 * sign) * 16.;
            let bend = u - 0.29;
            let across = (v - 0.49 + 0.18 * u - 0.021 * sign) * 26.;
            s * s
                * (-25. * bend * bend).exp()
                * (0.0024 * (-fold * fold).exp() * (fold * 4.2).sin()
                    + 0.0009 * (-across * across).exp() * (across * 3.3).sin())
        };
        let direction = if inner {
            radial * smooth(t)
        } else {
            outward.lerp(radial, smooth(t))
        };
        position += direction * (0.001 * relief + tension);
        let weight = if j <= SEAT { 0. } else { sign };
        // Reserve four low elastic bits for U. Eight bits alone make the
        // pinstripes step sideways as the inset curves across mesh rows.
        let elastic = (15. * (1. - smooth((v - 0.101) / 0.012))).round() as u8;
        let course = (4095. * u).round() as u16;
        Stitch {
            p: xyz(position, y),
            normal: Vec3::ZERO,
            color,
            params: [
                rough,
                (elastic << 4) | (course as u8 & 15),
                (course >> 4) as u8,
                (255. * v).round() as u8,
            ],
            weight,
        }
    }
}

struct Stitch {
    p: Vec3,
    normal: Vec3,
    color: [u8; 3],
    params: [u8; 4],
    weight: f32,
}

fn index(leg: usize, i: usize, j: usize) -> usize {
    if j > SEAT {
        leg * LEG + (ROWS - j) * CIRCLE + i
    } else if i > ARC {
        JOIN + ARC + i - 1
    } else {
        let ring = if j == SEAT {
            JOIN
        } else {
            JOIN + (CIRCLE - ARC - 1) + (SEAT - j) * 2 * ARC
        };
        ring + if leg == 0 {
            (2 * ARC - i) % (2 * ARC)
        } else {
            i
        }
    }
}

pub(super) fn build(
    batch: &mut Batch,
    body: &Assembly,
    lo: [f32; 3],
    hi: [f32; 3],
) -> Result<(), String> {
    let skin = body
        .meshes
        .iter()
        .find(|m| m.layer.starts_with("T09"))
        .ok_or("Missing garment fit")?;
    let fit = Fit::measure(skin, lo.into(), hi.into())?;
    sew(batch, &fit);
    Ok(())
}

// Round the two corners where a flat gusset meets a curved leg. A small
// binomial filter distributes the bend over the neighbouring columns,
// tapering to zero at the shared row, panel boundaries and hem.
fn round_inseam(fabric: &mut [Stitch]) {
    for leg in 0..2 {
        for j in SEAT + 1..ROWS - 8 {
            let weight = smooth((j - SEAT) as f32 / 4.) * smooth((ROWS - 8 - j) as f32 / 6.);
            for corner in [0, ARC] {
                let ids: [usize; 13] =
                    std::array::from_fn(|k| index(leg, (CIRCLE + corner + k - 6) % CIRCLE, j));
                let mut arc = ids.map(|id| fabric[id].p);
                for _ in 0..10 {
                    let prev = arc;
                    for k in 1..12 {
                        arc[k] = (prev[k - 1] + 2. * prev[k] + prev[k + 1]) * 0.25;
                    }
                }
                for k in 1..12 {
                    let p = &mut fabric[ids[k]].p;
                    let across = smooth(k.min(12 - k) as f32 / 4.);
                    *p = p.lerp(arc[k], weight * across);
                }
            }
        }
    }
}

fn sew(batch: &mut Batch, fit: &Fit) {
    let mut fabric = Vec::with_capacity(CAPS + 5);
    for leg in 0..2 {
        for j in (SEAT + 1..=ROWS).rev() {
            fabric.extend((0..CIRCLE).map(|i| fit.point(leg, i, j)));
        }
    }
    for j in (0..=SEAT).rev() {
        fabric.extend((0..ARC).map(|i| fit.point(1, i, j)));
        fabric.extend((1..=ARC).rev().map(|i| fit.point(0, i, j)));
        if j == SEAT {
            fabric.extend((ARC + 1..CIRCLE).map(|i| fit.point(1, i, j)));
        }
    }
    round_inseam(&mut fabric);

    // The two halves of each lower disk have distinct texture coordinates
    // at the same centre, with identical leg weights for every pose.
    for (first, n, weight) in [
        (0, CIRCLE, -1.),
        (LEG, CIRCLE, 1.),
        (CAPS - 2 * ARC, 2 * ARC, 0.),
    ] {
        let p = fabric[first..first + n].iter().map(|s| s.p).sum::<Vec3>() / n as f32;
        let top = first >= JOIN;
        for u in if top { &[128][..] } else { &[64, 192][..] } {
            fabric.push(Stitch {
                p,
                normal: if top { Vec3::Y } else { -Vec3::Y },
                color: [4, 6, 10],
                params: [210, 0, *u, if top { 0 } else { 255 }],
                weight,
            });
        }
    }
    let base = batch.vertices.len() as u32;
    let mut add = |mut face: [usize; 3], reverse: bool| {
        if reverse {
            face.swap(1, 2);
        }
        if face[0] < CAPS {
            let [a, b, c] = face.map(|i| fabric[i].p);
            let normal = (b - a).cross(c - a).normalize_or_zero();
            for i in face {
                fabric[i].normal += normal;
            }
        }
        batch.indices.extend(face.map(|i| base + i as u32));
    };
    for leg in 0..2 {
        for j in 1..=ROWS {
            let n = if j > SEAT { CIRCLE } else { ARC };
            for i in 0..n {
                let k = (i + 1) % CIRCLE;
                let [a, b, c, d] = [
                    index(leg, i, j),
                    index(leg, k, j),
                    index(leg, i, j - 1),
                    index(leg, k, j - 1),
                ];
                add([a, b, c], leg == 0);
                add([b, d, c], leg == 0);
            }
        }
        for i in 0..CIRCLE {
            let centre = CAPS + 2 * leg + usize::from(i >= CIRCLE / 2);
            add(
                [centre, leg * LEG + (i + 1) % CIRCLE, leg * LEG + i],
                leg == 0,
            );
        }
    }
    for i in 0..2 * ARC {
        add(
            [
                CAPS + 4,
                CAPS - 2 * ARC + i,
                CAPS - 2 * ARC + (i + 1) % (2 * ARC),
            ],
            false,
        );
    }

    for stitch in fabric {
        let [r, g, b] = stitch.color;
        let mut data = vertex(
            stitch.p.to_array(),
            stitch.normal.normalize_or_zero(),
            [r, g, b, 10],
            stitch.params,
        );
        // Signed fourth component drives the two independently moving cuffs.
        data[3] |= (super::pack_component(stitch.weight) as u32) << 24;
        batch.vertices.push(data);
    }
}
