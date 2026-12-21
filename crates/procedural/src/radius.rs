//! PSN 511 radial bones from the original LR, RR and assembly adjustments.
//! Each side has its own section profile, relief, end caps and topology.

use crate::Surface;
use std::f64::consts::PI;

mod fan;
mod left;
mod right;
mod subdivision;

fn g(x: f64, width: f64) -> f64 {
    (-(x / width).powi(2)).exp()
}

fn peak(t: f64, angle: f64, width: f64) -> f64 {
    g(2. * ((t - angle) / 2.).sin(), width)
}

fn smooth(u: f64) -> f64 {
    let t = u.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Assembly adjust.py seats both heads and shifts the right wrist. The
// transverse fit and shaft scaling tables have no rows for either radius.
fn canonical([x, y, z]: [f64; 3], left: bool) -> [f32; 3] {
    let [mut x, y, mut z] = [x, y, z].map(|value| value as f32 as f64);
    z += (if left { 2.15 } else { 1.2 }) * smooth((z - 976.) / 102.);
    if !left {
        x += 1.1 * smooth((914. - z) / 43.) * smooth((x + 256.) / 14.);
    }
    [x, z, -y].map(|v| (v as f32 as f64 / 1000.) as f32)
}

/// Build the original independent left and right radius surfaces in metres.
pub fn generate() -> Vec<(String, Surface)> {
    vec![
        ("Radius - left".to_owned(), left::build()),
        ("Radius - right".to_owned(), right::build()),
    ]
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
