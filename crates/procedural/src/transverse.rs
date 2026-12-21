//! Transverse registration of PSN511 long bones in the study's millimetre axes.
//! As in adjust.py the standing pose is applied between these two passes.

fn interpolate(samples: &[f64], u: f64) -> f64 {
    let lo = (u as usize).min(samples.len() - 2);
    samples[lo] + (samples[lo + 1] - samples[lo]) * (u - lo as f64)
}

// Smooth the transverse centre at 2% intervals using a 3% Gaussian window.
// For equally spaced knots, consecutive weight ratios differ by a constant.
// Start at the nearest knot and walk both ways to avoid exp per point per knot.
fn centres(points: &[[f32; 3]], station: impl Fn(f32) -> f64) -> [f64; 51] {
    let mut sums = [(0., 0.); 51];
    let falloff = (-4_f64 / 9.).exp();
    let step = (-2_f64 / 9.).exp();
    for &[x, _, z] in points {
        let t = station(z);
        let index = (t / 2.).round() as usize;
        let delta = t - 2. * index as f64;
        let peak = (-delta * delta / 18.).exp();
        let drift = (2. * delta / 9.).exp();
        let x = f64::from(x);
        sums[index].0 += x * peak;
        sums[index].1 += peak;
        for direction in [-1, 1] {
            let mut k = index as isize + direction;
            let mut ratio = if direction == 1 {
                step * drift
            } else {
                step / drift
            };
            let mut weight = peak;
            while (0..51).contains(&k) {
                weight *= ratio;
                ratio *= falloff;
                let (weighted, total) = &mut sums[k as usize];
                *weighted += x * weight;
                *total += weight;
                k += direction;
            }
        }
    }
    sums.map(|(weighted, total)| weighted / total)
}

fn adjust(points: &mut [[f32; 3]], scale: impl Fn(f64) -> f64) {
    let (lo, hi) = points.iter().fold(
        (f32::INFINITY, f32::NEG_INFINITY),
        |(lo, hi), &[_, _, z]| (lo.min(z), hi.max(z)),
    );
    let station = |z: f32| f64::from((hi - z) / (hi - lo) * 100.);
    let axis = centres(points, station);
    for [x, _, z] in points {
        let t = station(*z);
        let dx = f64::from(*x) - interpolate(&axis, t / 2.);
        *x = (f64::from(*x) + dx * scale(t)) as f32;
    }
}

/// Before posing, fit [percent from top, photo ratio, mesh ratio] from
/// audit/baseline.csv. Keep the source's variable station spacing.
pub(crate) fn baseline(points: &mut [[f32; 3]], rows: &[[f64; 3]]) {
    let mut grid = [0.; 1001];
    let (mut start, mut scale) = (100, 0.);
    for &[percent, photo, mesh] in rows.iter().chain(&[[90., 1., 1.]]) {
        let end = (percent * 10.) as usize;
        let next = (0.75 * (photo / mesh - 1.)).clamp(-0.12, 0.1);
        for (i, sample) in grid[start..end].iter_mut().enumerate() {
            *sample = scale + (next - scale) * i as f64 / (end - start) as f64;
        }
        (start, scale) = (end, next);
    }
    // 2.4% Gaussian filter, truncated at +/-7%. Outside the support the
    // original profile and its convolution both vanish.
    let filter: [f64; 141] =
        std::array::from_fn(|i| (-0.5 * ((i as f64 - 70.) / 24.).powi(2)).exp());
    let norm: f64 = filter.iter().sum();
    let mut smoothed = [0.; 1001];
    for (i, &value) in grid.iter().enumerate().take(900).skip(100) {
        for (sample, &weight) in smoothed[i - 70..=i + 70].iter_mut().zip(&filter) {
            *sample += value * weight / norm;
        }
    }
    adjust(points, |t| interpolate(&smoothed, t * 10.));
}

/// After posing, apply the median [source pixels, mesh millimetres] ratio at
/// 30, 40, 50, 60 and 70% from audit/pre-calibration.csv to the shaft only.
pub(crate) fn calibrate(points: &mut [[f32; 3]], widths: &[[f64; 2]; 5]) {
    const MM_PER_PX: f64 = 0.8476890461108095;
    let mut ratios = widths.map(|[px, mm]| px * MM_PER_PX / mm);
    ratios.sort_unstable_by(f64::total_cmp);
    let amount = 0.35 * (ratios[2] - 1.);
    let ramp = |t: f32| {
        let u = t.clamp(0., 1.);
        f64::from(u * u * (3. - 2. * u))
    };
    adjust(points, |t| {
        amount * ramp((t as f32 - 12.) / 15.) * ramp((87. - t as f32) / 15.)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centres_match_direct_gaussian_averages() {
        let points = [
            [24., 0., 0.],
            [23., 0., 3.1],
            [28., 0., 39.7],
            [21., 0., 46.],
            [25., 0., 87.3],
            [20., 0., 100.],
        ];
        for (i, centre) in centres(&points, f64::from).into_iter().enumerate() {
            let mut sum = 0.;
            let mut total = 0.;
            for [x, _, t] in points {
                let weight = (-0.5 * ((f64::from(t) - 2. * i as f64) / 3.).powi(2)).exp();
                sum += f64::from(x) * weight;
                total += weight;
            }
            assert!((centre - sum / total).abs() < 1e-11, "knot {i}");
        }
    }

    #[test]
    fn shaft_fit_preserves_ends_and_tracks_the_posed_axis() {
        let mut points = vec![
            [30., 0., 0.],
            [30., 0., 100.],
            [29., 0., 50.],
            [31., 0., 50.],
        ];
        baseline(&mut points, &[[30., 2., 1.], [80., 2., 1.]]);
        assert_eq!(points[2][0], 28.9);
        assert_eq!(points[3][0], 31.1);
        for p in &mut points {
            p[0] += 24.;
        }
        calibrate(
            &mut points,
            &[[1., 1.], [3., 1.], [2., 1.], [8., 1.], [1., 1.]],
        );
        assert_eq!(&points[..2], &[[54., 0., 0.], [54., 0., 100.]]);
        let radius = 1.1 * (1. + 0.35 * (2. * 0.8476890461108095 - 1.));
        for (p, expected) in points[2..].iter().zip([54. - radius, 54. + radius]) {
            assert!((f64::from(p[0]) - expected).abs() < 5e-6);
        }
    }
}
