//! Predict the three skin controls from the existing Rest grain positions.
//! The original falloff used the pre-extrusion skin basis. Response and lag
//! used a different inward shell and diffused regional weights. Keep signed
//! differences to the original IEEE words for every component.
use super::{SKIN_BYTES, generate::LID as MARGIN};

type Point = [f32; 3];
const COUNT: usize = SKIN_BYTES / 44;

fn point(row: &[u8; 12]) -> Result<Point, String> {
    let p = crate::triplet(*row).map(f32::from_bits);
    if p.iter().all(|v| v.is_finite() && v.abs() <= 5000.) {
        Ok(p)
    } else {
        Err("Invalid rest grain coordinate".into())
    }
}

fn smooth(t: f32) -> f32 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

// Fixed evaluation order on native and WebAssembly. A fourth-order Taylor
// step over 1/2048 of the exponent, followed by eleven repeated squarings.
// Past six standard deviations the contribution rounds away at the base tint.
fn gaussian(value: f32, mean: f32, sigma: f32) -> f32 {
    let x = f64::from((value - mean) / sigma);
    if x.abs() >= 6. {
        return 0.;
    }
    let t = -x * x / 4096.;
    let mut y = 1. + t * (1. + t * (0.5 + t * (1. / 6. + t / 24.)));
    for _ in 0..11 {
        y *= y;
    }
    y as f32
}

// The two region ramps and three Gaussian terms come from the original
// volume fit and vascular response controls, in scene millimetres.
fn response([x, y, z]: Point) -> f32 {
    let x = x.abs();
    let arm = smooth((x - 155.) / 47.) * smooth((z - 510.) / 130.) * smooth((1480. - z) / 160.);
    let head = (1. - arm) * smooth((z - 1430.) / 110.);
    weighted_response([x, y, z], [arm, head])
}

fn weighted_response([x, y, z]: Point, [arm, head]: [f32; 2]) -> f32 {
    let x = x.abs();
    (0.37
        + 0.33 * head
        + 0.37 * gaussian(z, 1590., 32.) * gaussian(x, 43., 20.) * gaussian(y, -100., 70.)
        + 0.31 * arm * gaussian(z, 720., 99.)
        + 0.15 * gaussian(z, 1290., 95.))
    .min(1.)
}

fn squared([x, y, z]: Point) -> f32 {
    x * x + y * y + z * z
}

fn delta(a: Point, b: Point) -> Point {
    std::array::from_fn(|k| a[k] - b[k])
}

struct Orbit {
    margin: [Point; MARGIN],
    centre: Point,
    axis: Point,
    inv_extent: Point,
    width2: f32,
    inv_height: f32,
}

impl Orbit {
    fn new(rows: &[[u8; 12]], side: f32) -> Result<Self, String> {
        if rows.len() != MARGIN {
            return Err("Incomplete lid margin".into());
        }
        let mut margin = [[0.; 3]; MARGIN];
        for (p, row) in margin.iter_mut().zip(rows) {
            *p = point(row)?;
        }
        Self::from_margin(margin, side)
    }

    fn from_margin(margin: [Point; MARGIN], side: f32) -> Result<Self, String> {
        let mut centre = [0.; 3];
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for p in &margin {
            for i in 0..3 {
                centre[i] += p[i];
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        centre = centre.map(|x| x / MARGIN as f32);
        let [width, _, height] = delta(hi, lo);
        if width < 1. || height < 1. {
            return Err("Invalid lid margin".into());
        }
        // Mean dimensionless pupil offsets and orbital muscle extents,
        // divided by the width of the two original 42-point lid margins.
        let bias = [side * 0.068_28, 0.180_52, 0.064_49];
        let axis = std::array::from_fn(|k| centre[k] + width * bias[k]);
        let inv_extent = [1.592_31, 1.111_49, 1.679_78].map(|x| 1. / (x * width));
        Ok(Self {
            margin,
            centre,
            axis,
            inv_extent,
            width2: width * width,
            inv_height: 2. / height,
        })
    }

    fn strength(&self, p: Point) -> f32 {
        let d = delta(p, self.axis);
        let r2 = squared(std::array::from_fn(|k| d[k] * self.inv_extent[k]));
        if r2 >= 4. {
            return 0.;
        }
        smooth(2. - r2.sqrt())
    }

    fn margin_fade(&self, p: Point) -> f32 {
        if squared(delta(p, self.centre)) >= self.width2 {
            return 1.;
        }
        let near = self
            .margin
            .iter()
            .map(|&v| squared(delta(p, v)))
            .fold(f32::INFINITY, f32::min);
        smooth(near.sqrt() * self.inv_height)
    }
}

fn pulse_lag(p: Point) -> f32 {
    squared(delta(p, [30., -20., 1250.])).sqrt() * 0.00115
}

fn orbital(p: Point, left: &Orbit, right: &Orbit) -> f32 {
    left.strength(p).max(right.strength(p)) * left.margin_fade(p) * right.margin_fade(p)
}

/// Evaluate the same shader on the fitted mesh. No correction stream is read.
pub(super) fn predict(
    points: &[Point],
    centres: [Point; 2],
    vascular: &[(Point, [f32; 2])],
) -> Result<Vec<Point>, String> {
    let valid = |p: &Point| p.iter().all(|v| v.abs() <= 5000.);
    if points.len() != COUNT
        || vascular.len() != COUNT
        || !points.iter().chain(&centres).all(valid)
        || !vascular
            .iter()
            .all(|(p, w)| valid(p) && w.iter().all(|v| (0.0..=1.0).contains(v)))
    {
        return Err("Invalid generated skin driver inputs".into());
    }
    let [r, l] = centres;
    let margins = &points[COUNT - 4 * MARGIN..COUNT - 2 * MARGIN];
    let mut right = Orbit::from_margin(margins[..MARGIN].try_into().unwrap(), -1.)?;
    let mut left = Orbit::from_margin(margins[MARGIN..].try_into().unwrap(), 1.)?;
    right.axis = r;
    left.axis = l;
    let mut controls = vec![[0.; 3]; COUNT];
    for i in 8..COUNT {
        let (p, weights) = vascular[i];
        controls[i] = [
            weighted_response(p, weights),
            pulse_lag(p),
            orbital(points[i], &left, &right),
        ];
    }
    Ok(controls)
}

/// Apply to the contiguous control and Rest grain spans after encoding
/// shader fields or before restoring them. Discard both spans on failure.
pub(super) fn transform(attrs: &mut [u8], grains: &[u8], encode: bool) -> Result<(), String> {
    if attrs.len() != COUNT * 12 || grains.len() != attrs.len() {
        return Err("Incorrect skin driver dimensions".into());
    }
    let points = grains.as_chunks::<12>().0;
    // The final 84 entries are extruded copies of the preceding margins.
    let right = Orbit::new(&points[COUNT - 4 * MARGIN..COUNT - 3 * MARGIN], -1.)?;
    let left = Orbit::new(&points[COUNT - 3 * MARGIN..COUNT - 2 * MARGIN], 1.)?;
    // The first eight vertices are fitting-box corners without skin drivers.
    for (row, raw) in attrs.as_chunks_mut::<12>().0.iter_mut().zip(points).skip(8) {
        let p = point(raw)?;
        // The shared pulse driver uses this reference point in the original
        // shader calibration. It is independent of the eye landmarks.
        let lag = pulse_lag(p);
        let mask = orbital(p, &left, &right);
        for (word, pred) in row
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip([response(p), lag, mask])
        {
            let value = u32::from_le_bytes(*word);
            let corrected = if encode {
                value.wrapping_sub(pred.to_bits())
            } else {
                value.wrapping_add(pred.to_bits())
            };
            *word = corrected.to_le_bytes();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_dimensions_and_absent_margin() {
        let mut grains = vec![0; COUNT * 12];
        let mut attrs = vec![0; grains.len()];
        assert!(transform(&mut attrs, &grains[1..], true).is_err());
        assert!(transform(&mut attrs, &grains, true).is_err());
        grains[(COUNT - 4 * MARGIN) * 12..][..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(transform(&mut attrs, &grains, false).is_err());
    }
    #[test]
    fn region_ramps_and_gaussian_support() {
        assert_eq!(response([0., 0., 0.]), 0.37);
        assert!(response([180., 0., 720.]) > response([0., 0., 720.]));
        assert_eq!(gaussian(720., 720., 99.), 1.);
        assert_eq!(gaussian(720. + 6. * 99., 720., 99.), 0.);
    }
    #[test]
    fn corrections_preserve_margin_fields_and_guard_rows() {
        let mut grains = vec![0; COUNT * 12];
        let mut attrs = vec![0; grains.len()];
        let rowbytes = [0.37_f32, -0., 0.75].map(f32::to_le_bytes);
        for row in attrs.as_chunks_mut::<12>().0 {
            row.copy_from_slice(rowbytes.as_flattened());
        }
        for (i, row) in grains.as_chunks_mut::<12>().0[COUNT - 4 * MARGIN..]
            .iter_mut()
            .enumerate()
        {
            let p = [(i % MARGIN) as f32, 0., (i % 4) as f32];
            row.copy_from_slice(p.map(f32::to_le_bytes).as_flattened());
        }
        let original = attrs.clone();
        transform(&mut attrs, &grains, true).unwrap();
        assert!(attrs[..96] == original[..96]);
        assert!(attrs != original);
        transform(&mut attrs, &grains, false).unwrap();
        assert!(attrs == original);
    }
}
