//! Cutting pattern. The narrow columns on the panel edges are raised
//! bindings and recessed stitch channels, so their highlights follow drape.
use super::{ARC, CIRCLE, ROWS, SEAT};

pub(super) const V_JOIN: f32 = 0.604;
const BAND: [f32; 17] = [
    0., 0.003, 0.006, 0.009, 0.013, 0.017, 0.022, 0.034, 0.056, 0.077, 0.09, 0.094, 0.098, 0.103,
    0.106, 0.110, 0.115,
];
const HEM: [f32; 10] = [
    0., 0.004, 0.008, 0.012, 0.022, 0.035, 0.041, 0.046, 0.051, 0.057,
];

pub(super) fn height(j: usize) -> f32 {
    match j {
        0..=16 => BAND[j],
        17..=SEAT => BAND[16] + (V_JOIN - BAND[16]) * (j - 16) as f32 / (SEAT - 16) as f32,
        _ if ROWS - j < HEM.len() => 1. - HEM[ROWS - j],
        _ => V_JOIN + (1. - HEM[9] - V_JOIN) * (j - SEAT) as f32 / (ROWS - 9 - SEAT) as f32,
    }
}

// U runs from the front centre to the back centre on each half. The
// remaining quarter of a leg closes the inseam below the shared saddle.
pub(super) fn panel(i: usize, v: f32) -> f32 {
    let rise = ((v - 0.11) / 0.62).clamp(0., 1.);
    let inset = 0.137 - 0.081 * rise.powi(2) * (3. - 2. * rise);
    let bow = (v * 4.5 - 0.7).sin();
    let front = 0.383 - 0.020 * bow;
    let rear = 0.607 + 0.019 * bow;
    let lerp = |a: usize, b: usize, start: f32, end: f32| {
        start + (end - start) * (i - a) as f32 / (b - a) as f32
    };
    match i {
        0..=3 => lerp(0, 3, 0., inset - 0.012),
        4..=9 => inset + (i as f32 - 6.) * 0.004,
        10..=22 => lerp(9, 22, inset + 0.012, front - 0.009),
        23..=26 => front + (i as f32 - 24.) * 0.0045,
        27..=41 => lerp(26, 41, front + 0.009, rear - 0.009),
        42..=45 => rear + (i as f32 - 43.) * 0.0045,
        46..=66 => lerp(45, 66, rear + 0.009, 0.990),
        67 => 0.995,
        ARC => 1.,
        _ => (CIRCLE - i) as f32 / (CIRCLE - ARC) as f32,
    }
}

// Linear RGB, roughness and displacement in millimetres.
pub(super) fn finish(i: usize, j: usize) -> ([u8; 3], u8, f32) {
    let ink = ([5, 8, 14], 160, 0.7);
    let trim = ([22, 30, 40], 144, 1.25);
    let seam = ([16, 22, 31], 158, 0.78);
    let groove = ([5, 8, 13], 205, -0.18);
    match j {
        0 | ROWS => ([4, 6, 10], 192, -0.8),
        1 | 14 | 79 => ([6, 9, 15], 172, 1.38),
        3 | 11 | 77 => trim,
        15 | 73 => groove,
        74 | 76 => seam,
        2..=13 | 75 | 78 => ink,
        _ => match i {
            0..=3 => ([9, 13, 20], 207, 0.),
            5 | 7 | 43 | 67 => seam,
            6 | 23 | 42 | ARC => groove,
            24 => trim,
            25..=41 => ([6, 10, 17], 188, 0.25),
            _ => ([10, 14, 22], 210, 0.),
        },
    }
}
