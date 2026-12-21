//! Round tubes swept along open cubic Bézier paths.
//!
//! The input frame is local Z-up metres, with a row-major affine map into
//! world Z-up metres. Registration uses world millimetres. [generate] returns
//! canonical assembly metres. [generate_source] retains the exact intermediate
//! coordinates for a subsequent armature calculation or source comparison.
//!
//! All paths and landmarks come from the caller. No mesh, path library,
//! deformation grid or per-vertex corrections are built into this module.
//! This is geometric construction only. Binding and pose are separate stages.

use crate::Surface;
use std::array::from_fn;

mod frame;
mod limit;
mod path;
mod registration;
#[cfg(test)]
mod tests;
mod topology;

pub use registration::{Grid, Landmark, Registration};

type V = [f32; 3];
const SIDES: usize = 12;
const STEPS: usize = 12;

/// Per-call bounds enforced before sampling, including repeated paths.
pub const MAX_PATHS: usize = 128;
/// The limit applies to the sum of control counts for one object.
pub const MAX_CONTROLS: usize = 512;

/// Local to world transform with no change of frame.
pub const IDENTITY: [[f32; 4]; 3] = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]];

/// A knot with absolute handle coordinates in the same frame as its position.
/// Omitted handles use the adjacent chord lengths and angular bisector.
/// The first incoming and last outgoing handles do not affect the curve.
#[derive(Clone, Copy, Debug)]
pub struct Control {
    pub position: [f32; 3],
    pub incoming: Option<[f32; 3]>,
    pub outgoing: Option<[f32; 3]>,
    /// Positive, dimensionless multiplier of [Sweep::radius_metres].
    pub radius: f32,
}

impl Control {
    /// Use automatic handles on both sides of this control.
    pub fn automatic(position: [f32; 3], radius: f32) -> Self {
        Self {
            position,
            radius,
            incoming: None,
            outgoing: None,
        }
    }
}

/// The source profiles all use twelve samples per segment and twelve sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// A tube with two open ends on each path.
    Open,
    /// Planar fills use separate copies of the end rings for split normals.
    Capped,
    /// One level of smooth Catmull-Clark limit sampling on an open tube.
    Subdivided,
}

/// One object. Separate paths share the profile and map. Reflections retain
/// the winding of the local triangles, matching the source indexing convention.
#[derive(Clone, Copy, Debug)]
pub struct Sweep<'a> {
    pub paths: &'a [&'a [Control]],
    pub profile: Profile,
    pub radius_metres: f32,
    pub transform: [[f32; 4]; 3],
}

/// Registered or unregistered positions in the study's Z-up millimetres.
#[derive(Debug)]
pub struct SourceSurface {
    pub positions_mm: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

fn add(a: V, b: V) -> V {
    from_fn(|i| a[i] + b[i])
}
fn sub(a: V, b: V) -> V {
    from_fn(|i| a[i] - b[i])
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    from_fn(|i| a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3])
}
fn normal(v: V) -> V {
    let length_squared = dot(v, v);
    if length_squared > 1e-35 {
        let inverse = 1. / length_squared.sqrt();
        v.map(|x| x * inverse)
    } else {
        [0.; 3]
    }
}

impl Sweep<'_> {
    fn validate(&self) -> Result<(), String> {
        if !(1..=MAX_PATHS).contains(&self.paths.len()) {
            return Err("A sweep needs between 1 and 128 paths".into());
        }
        if !self.radius_metres.is_finite() || self.radius_metres <= 0. {
            return Err("Sweep radius must be finite and positive".into());
        }
        let [a, b, c] = self.transform.map(|[x, y, z, _]| [x, y, z]);
        let determinant = dot(a, cross(b, c));
        if !determinant.is_finite()
            || determinant == 0.
            || !self.transform.iter().flatten().all(|x| x.is_finite())
        {
            return Err("Sweep transform must be finite and invertible".into());
        }
        let mut remaining = MAX_CONTROLS;
        for &points in self.paths {
            if !(2..=remaining).contains(&points.len()) {
                return Err(
                    "Each path needs at least two knots and the object allows at most 512".into(),
                );
            }
            remaining -= points.len();
            for point in points {
                let radius = point.radius * self.radius_metres;
                if !(radius > 0. && radius <= 100.)
                    || std::iter::once(point.position)
                        .chain(point.incoming)
                        .chain(point.outgoing)
                        .flatten()
                        .any(|x| !x.is_finite() || x.abs() > 100.)
                {
                    return Err(
                        "Invalid sweep control or radius outside the 100 m local extent".into(),
                    );
                }
            }
        }
        Ok(())
    }
}

/// Generate source coordinates before skeletal deformation. The optional
/// registration can be reused across objects to share grid samples.
///
/// Each path needs at least two controls. Local positions and handles must
/// fit within ±100 m per axis. Scaled radii must lie in (0, 100] m. Invalid
/// transforms, coincident samples, singular tangents and non-finite output
/// return an error. A valid sweep may still intersect itself at tight bends.
pub fn generate_source(
    sweep: &Sweep<'_>,
    mut registration: Option<&mut Registration>,
) -> Result<SourceSurface, String> {
    sweep.validate()?;
    let mut mesh = topology::build(sweep)?;
    for position in &mut mesh.positions_mm {
        let world = sweep
            .transform
            .map(|[x, y, z, t]| (dot(*position, [x, y, z]) + t) * 1000.);
        if !world.iter().all(|x| x.is_finite()) {
            return Err("Sweep exceeds the representable world coordinates".into());
        }
        *position = if let Some(field) = registration.as_deref_mut() {
            field.warp(world)?
        } else {
            world
        };
    }
    Ok(mesh)
}

/// Generate the same surface in the assembly's right-handed Y-up metres.
/// Input validation and limits are described on [generate_source].
pub fn generate(
    sweep: &Sweep<'_>,
    registration: Option<&mut Registration>,
) -> Result<Surface, String> {
    let SourceSurface {
        mut positions_mm,
        triangles,
    } = generate_source(sweep, registration)?;
    for p in &mut positions_mm {
        let [x, y, z] = *p;
        *p = [x, z, -y].map(|v| (f64::from(v) / 1000.) as f32);
    }
    Ok(Surface {
        vertices: positions_mm,
        triangles,
    })
}
