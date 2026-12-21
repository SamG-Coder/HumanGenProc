//! Single-precision field evaluation for the PSN 511 modelling scripts.
//! The reference used NumPy arrays. A one-ulp change near a crossing can
//! propagate through later edge collapse decisions. Use the same split
//! constants and polynomial coefficients as NumPy on the study machine.
//! <https://github.com/numpy/numpy/blob/main/numpy/_core/src/umath/loops_trigonometric.dispatch.cpp>
//! <https://github.com/numpy/numpy/blob/main/numpy/_core/src/umath/npy_simd_data.h>

/* NumPy coefficient attribution
Copyright (c) 2005-2025, NumPy Developers.
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

    * Redistributions of source code must retain the above copyright
       notice, this list of conditions and the following disclaimer.

    * Redistributions in binary form must reproduce the above
       copyright notice, this list of conditions and the following
       disclaimer in the documentation and/or other materials provided
       with the distribution.

    * Neither the name of the NumPy Developers nor the names of any
       contributors may be used to endorse or promote products derived
       from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
*/

use std::f32::consts::{FRAC_2_PI, LOG2_E};

mod tanh;
pub use tanh::tanh;

#[inline]
fn horner<const N: usize>(x: f32, coefficients: [f32; N]) -> f32 {
    coefficients[1..]
        .iter()
        .fold(coefficients[0], |p, &c| p.mul_add(x, c))
}

// Cody-Waite reduction to [-pi/4,pi/4] followed by quadrant selection.
#[inline]
fn trig(x: f32, shift: i32) -> f32 {
    if x.abs() > 71_476.06 {
        return if shift == 0 { x.sin() } else { x.cos() };
    }
    // Round the exact product to the nearest integer in one fused step.
    let n = x.mul_add(FRAC_2_PI, 12_582_912.) - 12_582_912.;
    let quadrant = n as i32 + shift;
    let mut r = x;
    // Leading part of -pi/2 with three low mantissa bits cleared.
    for term in [
        f32::from_bits(0xbfc9_0fd8),
        -3.139_164_7e-7,
        -5.390_302_5e-15,
    ] {
        r = n.mul_add(term, r);
    }
    let z = r * r;
    let value = if quadrant & 1 == 0 {
        let p = horner(
            z,
            [
                2.840_409_7e-6,
                -0.000_198_564_91,
                0.008_333_397,
                -0.166_666_67,
            ],
        );
        (p * z).mul_add(r, r)
    } else {
        horner(z, [2.437_226_6e-5, -0.001_388_652, 0.041_666_62, -0.5, 1.])
    };
    if quadrant & 2 == 0 { value } else { -value }
}

#[inline]
pub fn sin(x: f32) -> f32 {
    trig(x, 0)
}

#[inline]
pub fn cos(x: f32) -> f32 {
    trig(x, 1)
}

/// Reduce x to +/-ln(2)/2 and evaluate the degree (5, 2)
/// minimax rational approximation before restoring its binary exponent.
#[inline]
pub fn exp(x: f32) -> f32 {
    if x <= -103.972_084 {
        return 0.;
    }
    if x >= 88.722_84 {
        return f32::INFINITY;
    }
    let n = (x * LOG2_E).round_ties_even();
    let r = n.mul_add(-1.428_606_8e-6, n.mul_add(-0.693_145_75, x));
    let p = horner(
        r,
        [
            0.000_508_276_3,
            0.006_757_897,
            0.051_145_12,
            0.247_361_54,
            0.725_766_5,
            1.,
        ],
    );
    let q = horner(r, [0.021_595_094, -0.274_233_55, 1.]);
    // Form the power in f64 to keep the full subnormal range.
    let scale = f64::from_bits(((1023 + n as i32) as u64) << 52);
    (f64::from(p / q) * scale) as f32
}

/// Fractional powers for the study's superellipses, with finite x >= 0
/// and p > 0. A cubic exponential over 1/64-octave intervals reproduces
/// the rounding at the sampled surfaces on both native and WebAssembly.
/// Even rounding a full-precision power to f32 changes some crossings.
#[inline]
pub fn pow(x: f32, p: f32) -> f32 {
    use std::f64::consts::LN_2;
    if x == 0. {
        return 0.;
    }
    let y = f64::from(p) * f64::from(x).ln();
    let slot = (y * (64. / LN_2)).round_ties_even();
    let r = y - slot * (LN_2 / 64.);
    let exp_r = 1. + r * (1. + r * (0.5 + r / 6.));
    ((slot / 64.).exp2() * exp_r) as f32
}

// Round once to f32 after the angular calculation. This avoids the
// platform-specific last-bit differences of single-precision atan2.
#[inline]
pub fn atan2(y: f32, x: f32) -> f32 {
    f64::from(y).atan2(f64::from(x)) as f32
}

/// The reference evaluates the length in double precision.
#[inline]
pub fn hypot(x: f32, y: f32) -> f32 {
    let (x, y) = (f64::from(x), f64::from(y));
    (x * x + y * y).sqrt() as f32
}

/// Interpolate the PSN 511 section controls with shape-preserving cubic
/// Hermite segments. Use one-sided endpoint estimates and weighted harmonic
/// means on monotone intervals. Values beyond the controls use the end knots.
pub fn pchip(knots: &[f64], values: &[f64], x: f64) -> f64 {
    let n = knots.len();
    assert!(n >= 2 && n == values.len());
    if x <= knots[0] {
        return values[0];
    }
    if x >= knots[n - 1] {
        return values[n - 1];
    }
    let i = knots.partition_point(|&k| k <= x) - 1;
    let width = |k: usize| knots[k + 1] - knots[k];
    let secant = |k: usize| (values[k + 1] - values[k]) / width(k);
    let end = |a, b| {
        let (s, t) = (secant(a), secant(b));
        let (h, k) = (width(a), width(b));
        let d = ((2. * h + k) * s - h * t) / (h + k);
        if d * s <= 0. {
            0.
        } else if s * t < 0. && d.abs() > 3. * s.abs() {
            3. * s
        } else {
            d
        }
    };
    let slope = |a: usize| {
        if n == 2 {
            secant(0)
        } else if a == 0 {
            end(0, 1)
        } else if a + 1 == n {
            end(n - 2, n - 3)
        } else {
            let (s, t) = (secant(a - 1), secant(a));
            if s * t <= 0. {
                return 0.;
            }
            let (h, k) = (width(a - 1), width(a));
            let (u, v) = (2. * k + h, k + 2. * h);
            (u + v) / (u / s + v / t)
        }
    };
    let t = (x - knots[i]) / width(i);
    values[i]
        + t * (t * (3. - 2. * t) * (values[i + 1] - values[i])
            + (1. - t) * width(i) * ((1. - t) * slope(i) - t * slope(i + 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_interpolation() {
        let sample = |x| pchip(&[0., 1., 2.], &[0., 1., 0.], x);
        assert_eq!(sample(-1.), 0.);
        assert_eq!(sample(0.5), 0.75);
        assert_eq!(sample(1.), 1.);
        assert_eq!(sample(1.5), 0.75);
        assert_eq!(sample(3.), 0.);
    }

    #[test]
    fn superellipse_powers() {
        assert_eq!(pow(0., 2.18), 0.);
        assert_eq!(pow(1., 2.18), 1.);
        assert_eq!(pow(0.5101, 2.18).to_bits(), 1_047_268_006);
        let x = f32::from_bits(1_066_790_490);
        assert_eq!(pow(x, (1.0_f64 / 2.25) as f32).to_bits(), 1_065_964_039);
    }

    #[test]
    fn field_rounding() {
        for (x, y, s, c, e) in [
            (403.1718, -13.591835, 0x3f5d_cc9f, 0x3eff_aa16, 0x35a7_dc88),
            (-432.32175, -65.29587, 0x3f70_3c8b, 0x3eb0_e395, 0x105e_8c63),
            (172.73082, -27.698677, 0x3d68_6e3a, 0xbf7f_9666, 0x2b83_87dd),
        ] {
            assert_eq!(sin(x).to_bits(), s);
            assert_eq!(cos(x).to_bits(), c);
            assert_eq!(exp(y).to_bits(), e);
        }
        assert_eq!(exp(-120.), 0.);
        assert_eq!(exp(0.), 1.);
        assert_eq!(hypot(3., 4.), 5.);
        assert_eq!(atan2(1., 0.), std::f32::consts::FRAC_PI_2);
    }
}
