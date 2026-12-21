//! The symmetric half-field from PSN511/model/atlas.py. Positive and
//! midline features are evaluated once, in construction order. The sculpt
//! that follows the symmetric isosurface is deliberately asymmetric.

use crate::{Surface, isosurface};
use glam::{DVec2, DVec3};

const HALF_X: usize = 169;
const NY: usize = 213;
const NZ: usize = 105;
const STEP: f64 = 0.25;

#[derive(Clone, Copy)]
struct Ellipsoid {
    centre: DVec3,
    radii: DVec3,
    sin: f64,
    cos: f64,
}

impl Ellipsoid {
    fn project(self, xy: DVec2) -> DVec2 {
        let d = xy - self.centre.truncate();
        DVec2::new(
            (d.x * self.cos + d.y * self.sin) / self.radii.x,
            (d.y * self.cos - d.x * self.sin) / self.radii.y,
        )
    }

    // Outside the ellipse, the full distance is at least this large
    // because the inverse gradient is bounded below by the shortest radius.
    fn lower(self, projected: DVec2) -> f64 {
        (projected.length() - 1.) * self.radii.min_element()
    }
}

enum Shape {
    Ellipsoid(Ellipsoid),
    Sweep {
        start: DVec3,
        radius: f64,
        axis: DVec3,
        length: f64,
        slope: f64,
        bias: f64,
    },
}

struct Feature {
    shape: Shape,
    k: f64,
    subtract: bool,
}

fn oval(centre: [f64; 3], radii: [f64; 3], degrees: f64, k: f64) -> Feature {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Feature {
        shape: Shape::Ellipsoid(Ellipsoid {
            centre: centre.into(),
            radii: radii.into(),
            sin,
            cos,
        }),
        k,
        subtract: false,
    }
}

fn hollow(centre: [f64; 3], radii: [f64; 3], degrees: f64, k: f64) -> Feature {
    Feature {
        subtract: true,
        ..oval(centre, radii, degrees, k)
    }
}

// The canal is the envelope of a ball with a linearly varying radius.
fn canal([x, y, z, radius]: [f64; 4], [u, v, w, tip]: [f64; 4], k: f64) -> Feature {
    let start = DVec3::new(x, y, z);
    let segment = DVec3::new(u, v, w) - start;
    let length = segment.length();
    let slope = (tip - radius) / length;
    Feature {
        shape: Shape::Sweep {
            start,
            radius,
            axis: segment / length,
            length,
            slope,
            bias: slope / (1. - slope * slope).sqrt(),
        },
        k,
        subtract: true,
    }
}

fn features() -> Vec<Feature> {
    let transverse = [
        [24.27, 9.2, -11., 4.33],
        [25.61, 9.8, -1., 3.69],
        [25.55, 11., 5., 4.12],
    ];
    let groove = [
        [25.9, 11.1, 5.04, 4.43],
        [22.9, 18.42, 4.51, 3.92],
        [17.04, 20.92, 4.05, 3.38],
        [10.1, 20.83, 4.18, 3.63],
    ];
    vec![
        // Anterior arch and longus colli attachment.
        oval([0., -2.55, 0.7], [12.55, 3.7, 5.7], 0., 1.25),
        oval([0., -6.5, -0.1], [3.4, 2.25, 3.85], 0., 1.25),
        oval([0., -7.2, -1.1], [2.3, 1.6, 2.92], 0., 1.25),
        // Lateral mass and superior and inferior articular rims.
        oval([12.25, 2., 0.2], [5.3, 7.3, 6.9], -29., 2.3),
        oval([14.95, 8.4, 0.65], [7.1, 10., 8.64], -14., 2.4),
        oval([17.52, 13., 2.2], [5.12, 5.9, 7.65], -15., 2.1),
        oval([14., 8., -5.3], [8.28, 8.52, 4.4], -19., 1.63),
        oval([14., 8., -6.9], [8.2, 8.35, 2.45], -18., 0.86),
        oval([14.32, 3.55, 7.45], [6.65, 7.45, 4.18], -14., 1.52),
        oval([17.73, 12.65, 7.66], [5.7, 7.65, 4.01], -16., 1.7),
        oval([18.49, 7.8, 6.38], [4.72, 8.82, 4.99], -12., 1.21),
        oval([8.47, 10.5, 0.78], [2.25, 2.33, 2.8], -6., 0.96),
        hollow([8.45, 11.5, 6.87], [3.12, 3.67, 3.96], -18., 0.97),
        // Transverse process with bridges around the foramen.
        oval([25.1, 9.6, -1.68], [10.05, 6.97, 3.74], 15., 2.34),
        oval([26.25, 5.6, -1.02], [8.8, 2.62, 2.66], 16., 1.3),
        oval([27., 14., -1.33], [8.65, 3.12, 3.38], 6., 1.5),
        oval([33.35, 11.2, -1.48], [3.96, 5.85, 4.08], -13., 1.62),
        oval([34.42, 13.9, -1.17], [3.72, 3.55, 3.46], -14., 1.),
        oval([33.07, 7.6, -1.2], [3.12, 3.92, 2.87], -27., 1.),
        canal(transverse[0], transverse[1], 0.88),
        canal(transverse[1], transverse[2], 0.88),
        // Posterior arch, artery groove and caudal valley.
        oval([16.06, 17.7, 0.12], [3.79, 8.59, 4.46], 13., 2.1),
        oval([13.41, 24., 0.14], [3.19, 7.88, 4.31], 35., 1.92),
        oval([7.76, 29.04, 0.43], [8.64, 3.29, 4.27], -21., 1.56),
        oval([0., 30.85, 0.76], [5.61, 3.38, 4.49], 0., 1.65),
        canal(groove[0], groove[1], 0.9),
        canal(groove[1], groove[2], 0.9),
        canal(groove[2], groove[3], 0.9),
        hollow([17.2, 19.1, -6.24], [7., 5., 3.55], -9., 1.25),
        oval([0., 33., 0.2], [4.65, 3.4, 4.23], 0., 1.8),
        oval([0., 35.46, -0.5], [2.87, 1.89, 2.63], 0., 0.78),
        // Dens fovea and paired articular bowls.
        hollow([0., 5.38, 1.], [7.74, 6.63, 10.1], 0., 0.58),
        hollow([16., 8., 18.2], [12.54, 15.48, 10.11], -14., 0.54),
        hollow([14., 8., -24.1], [25., 25., 16.2], 0., 0.72),
    ]
}

impl Feature {
    fn smooth_min(&self, a: f64, b: f64) -> f64 {
        a.min(b) - (0.25 / self.k) * (self.k - (a - b).abs()).max(0.).powi(2)
    }

    fn column(&self, xy: DVec2, values: &mut [f64; NZ], bounds: &mut [f64; 2]) {
        // The smooth minimum is exactly its smaller argument beyond k.
        // Skip a feature only if it cannot affect any sample in the column.
        let [min, max] = *bounds;
        let limit = self.k + if self.subtract { -min } else { max };
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        let mut blend = |old: f64, distance: f64| {
            let a = if self.subtract { -old } else { old };
            let d = self.smooth_min(a, distance);
            let value = if self.subtract { -d } else { d };
            lo = lo.min(value);
            hi = hi.max(value);
            value
        };
        match self.shape {
            Shape::Ellipsoid(oval) => {
                let projected = oval.project(xy);
                let uv = projected.length_squared();
                if uv >= 1. && oval.lower(projected) > limit {
                    return;
                }
                let Ellipsoid { centre, radii, .. } = oval;
                let gradient = (projected / radii.truncate()).length_squared();
                for (i, d) in values.iter_mut().enumerate() {
                    let w = (i as f64 * STEP - 12. - centre.z) / radii.z;
                    let r = (uv + w * w).sqrt();
                    // Divide by the gradient magnitude to express the
                    // first-order distance and smoothing widths in mm.
                    let distance = if r == 0. {
                        -radii.min_element()
                    } else {
                        (r - 1.) * (r / (gradient + (w / radii.z).powi(2)).sqrt())
                    };
                    *d = blend(*d, distance);
                }
            }
            Shape::Sweep {
                start,
                radius,
                axis,
                length,
                slope,
                bias,
            } => {
                // Bound the sweep by a ball around the segment midpoint.
                let offset = start.truncate() - xy + 0.5 * axis.truncate() * length;
                if offset.length() - 0.5 * length - radius - (slope * length).max(0.) > limit {
                    return;
                }
                for (i, d) in values.iter_mut().enumerate() {
                    let v = xy.extend(i as f64 * STEP - 12.) - start;
                    let along = v.dot(axis);
                    let t = (along + bias * (v - along * axis).length()).clamp(0., length);
                    let distance = (v - t * axis).length() - (radius + t * slope);
                    *d = blend(*d, distance);
                }
            }
        }
        *bounds = [lo, hi];
    }
}

// Subtractions only increase the field. Bound the union on this column
// and all its neighbours by allowing a grid diagonal in the XY plane.
// A positive bound means no cell touching this column can cross zero.
fn touches(parts: &[Feature], xy: DVec2) -> bool {
    let mut d = f64::INFINITY;
    for part in parts {
        if part.subtract {
            continue;
        }
        let Shape::Ellipsoid(oval) = part.shape else {
            return true;
        };
        let lower = oval.lower(oval.project(xy)) - STEP * std::f64::consts::SQRT_2;
        d = part.smooth_min(d, lower);
        if d <= 0. {
            return true;
        }
    }
    false
}

pub(super) fn contour() -> Surface {
    let parts = features();
    let mut grid = Vec::with_capacity(HALF_X * NY * NZ);
    for i in 0..HALF_X {
        for j in 0..NY {
            let xy = DVec2::new(i as f64 * STEP, j as f64 * STEP - 12.);
            if !touches(&parts, xy) {
                grid.extend([1.0; NZ]);
                continue;
            }
            let mut column = [f64::INFINITY; NZ];
            let mut bounds = [f64::INFINITY; 2];
            for part in &parts {
                part.column(xy, &mut column, &mut bounds);
            }
            grid.extend(column.map(|d| d as f32));
        }
    }
    let mut surface = isosurface::marching_cubes_with(
        [2 * HALF_X - 1, NY, NZ],
        [-42., -12., -12.],
        STEP,
        |[i, j, k]| grid[(i.abs_diff(HALF_X - 1) * NY + j) * NZ + k],
    );
    // atlas_iso.py extracts with ascending winding. Edge creation happens
    // before the subsequent normal correction.
    for face in &mut surface.triangles {
        face.reverse();
    }
    surface
}
