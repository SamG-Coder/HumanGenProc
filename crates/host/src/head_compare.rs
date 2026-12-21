//! Image-space diagnostics for aligned RGBA8 portraits. Neither score measures
//! anatomical distance. Lighting, hair and background also produce edges.

/// Return an opaque overlay plus a normalized error in 0..=1. Pixels outside
/// the reference (zero alpha) contribute nothing to either score. With no
/// samples or edges there is no measured disagreement and the score is zero.
///
/// Colour uses mean absolute sRGB channel difference divided by 255. The
/// black-red-yellow-white ramp amplifies small errors 3x for inspection.
/// Shape counts unmatched Sobel edge pixels across both images, divided by
/// their combined edge count. A match can be up to one pixel away in each
/// axis. Cyan marks reference-only edges, orange model-only, grey matched.
pub fn compare(
    model: &[u8],
    reference: &[u8],
    width: usize,
    height: usize,
    shape: bool,
) -> (Vec<u8>, f32) {
    let size = width.checked_mul(height).and_then(|n| n.checked_mul(4));
    assert_eq!(size, Some(model.len()));
    assert_eq!(model.len(), reference.len());
    let mut map = vec![0; model.len()];
    let mut error = 0u64;
    let mut total = 0u64;
    if shape {
        let edges = edge_masks(model, reference, width, height);
        for (i, pixel) in map.chunks_exact_mut(4).enumerate() {
            pixel[3] = 255;
            let mask = edges[i];
            if mask == 0 {
                continue;
            }
            total += u64::from(mask.count_ones());
            // Edge centres never touch the border.
            let matched = mask == 3
                || [i - width, i, i + width]
                    .into_iter()
                    .any(|j| (edges[j - 1] | edges[j] | edges[j + 1] | mask) == 3);
            let rgb = if matched {
                [171, 186, 191]
            } else {
                error += 1;
                if mask == 1 {
                    [255, 131, 36]
                } else {
                    [0, 224, 255]
                }
            };
            pixel[..3].copy_from_slice(&rgb);
        }
    } else {
        for ((pixel, a), b) in map
            .chunks_exact_mut(4)
            .zip(model.chunks_exact(4))
            .zip(reference.chunks_exact(4))
        {
            pixel[3] = 255;
            if b[3] == 0 {
                continue;
            }
            let sum = u16::from(a[0].abs_diff(b[0]))
                + u16::from(a[1].abs_diff(b[1]))
                + u16::from(a[2].abs_diff(b[2]));
            error += u64::from(sum);
            total += 3 * 255;
            for (channel, offset) in pixel.iter_mut().zip([0, 255, 510]) {
                *channel = (3 * sum).saturating_sub(offset).min(255) as u8;
            }
        }
    }
    (map, error as f32 / total.max(1) as f32)
}

fn edge_masks(model: &[u8], reference: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut masks = vec![0; w * h];
    if w < 3 || h < 3 {
        return masks;
    }
    let luma =
        |p: &[u8]| (54 * i32::from(p[0]) + 183 * i32::from(p[1]) + 19 * i32::from(p[2])) >> 8;
    let values: Vec<_> = model
        .chunks_exact(4)
        .zip(reference.chunks_exact(4))
        .map(|(m, r)| (luma(m), luma(r), r[3]))
        .collect();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            let patch = [
                i - w - 1,
                i - w,
                i - w + 1,
                i - 1,
                i,
                i + 1,
                i + w - 1,
                i + w,
                i + w + 1,
            ]
            .map(|k| values[k]);
            // Do not mistake a cut-out boundary for a feature in either image.
            if patch.iter().any(|p| p.2 == 0) {
                continue;
            }
            masks[i] = sobel(patch.map(|p| p.0)) | (sobel(patch.map(|p| p.1)) << 1);
        }
    }
    masks
}

fn sobel([a, b, c, d, _, f, g, h, i]: [i32; 9]) -> u8 {
    let dx = c - a + 2 * (f - d) + i - g;
    let dy = g - a + 2 * (h - b) + i - c;
    // A straight step of 40 grey levels gives a Sobel response of 160.
    u8::from(dx * dx + dy * dy >= 160 * 160)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(x: usize) -> Vec<u8> {
        (0..90)
            .flat_map(|i| {
                let c = if i % 10 < x { 0 } else { 255 };
                [c, c, c, 255]
            })
            .collect()
    }

    #[test]
    fn edges_allow_jitter_but_distinguish_displacement() {
        let a = step(3);
        for x in [2, 3, 4] {
            assert_eq!(compare(&a, &step(x), 10, 9, true).1, 0.);
        }
        let (map, score) = compare(&a, &step(7), 10, 9, true);
        assert_eq!(score, 1.);
        assert_eq!(&map[52..56], &[255, 131, 36, 255]);
        assert_eq!(&map[68..72], &[0, 224, 255, 255]);
        assert!(map.chunks_exact(4).all(|p| p[3] == 255));
    }

    #[test]
    fn mask_boundary_does_not_introduce_edges() {
        let mut r = step(5);
        for p in r.chunks_exact_mut(4) {
            p[3] = p[0];
        }
        for shape in [true, false] {
            assert_eq!(compare(&step(0), &r, 10, 9, shape).1, 0.);
        }
    }

    #[test]
    fn colour_score_excludes_transparency_and_display_gain() {
        let a = [0; 8];
        let r = [255, 0, 0, 255, 255, 255, 255, 0];
        let (map, score) = compare(&a, &r, 2, 1, false);
        assert_eq!(score, 1. / 3.);
        assert_eq!(map, [255, 255, 255, 255, 0, 0, 0, 255]);
        assert_eq!(compare(&a, &r, 2, 1, true).1, 0.);
    }
}
