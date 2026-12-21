//! Decode scene-linear tissue colours from coordinates on a shader ramp.
//!
//! The original Blender graph samples noise at each mesh's "Rest grain"
//! coordinates. These coordinates are unavailable after page splitting.
//! Keep the evaluated ramp coordinate (R+G+B) and two small corrections.
//! Rust regenerates the linear RGB8 path from the connected shader nodes.
//! Every residual survives, including fine grain and quantisation.
//!
//! The shader coefficients, profile order, rounding and predictor are part
//! of the wire format. Integer evaluation keeps native and WASM identical.

const IVORY_CODE: [u8; 8] = [0, 0, 0, 255, 0, 0, 0, 0];
const IVORY: [u8; 8] = [181, 148, 107, 255, 173, 255, 0, 0];

// The longest ramp (Cord) crosses 332 channel thresholds.
const STEPS: usize = 333;

struct Ramp {
    rough: u8,
    // R and G determine B at a given channel sum.
    path: [[u8; 2]; STEPS],
    first: i32,
    last: i32,
    mid: i32,
}

const fn ramp(rough: u8, mix: i64, low: [i64; 3], high: [i64; 3]) -> Ramp {
    // Blender's Multiply branch is c*(1-mix+mix*noise). Sample it at its
    // nominal factor 1/2. Endpoints use milliunits in linear RGB8.
    const UNIT: i64 = 200_000;
    let gain = 200 - mix;
    let mut c = [0; 3];
    let mut dn = [0; 3];
    let mut slope = [0; 3];
    let (mut sum, mut last) = (0i32, 0i32);
    let mut i = 0;
    while i < 3 {
        let v = low[i] * gain;
        let end = high[i] * gain;
        c[i] = ((v + UNIT / 2) / UNIT) as u8;
        slope[i] = end - v;
        assert!(slope[i] > 0);
        dn[i] = (c[i] as i64) * UNIT + UNIT / 2 - v;
        sum += c[i] as i32;
        last += ((end + UNIT / 2) / UNIT) as i32;
        i += 1;
    }
    assert!(last - sum < STEPS as i32);
    let mut r = Ramp {
        rough,
        path: [[0; 2]; STEPS],
        first: sum,
        last,
        mid: (last + sum) / 2,
    };
    // Each quantisation threshold advances one component by one. Sorting
    // the crossing parameters dn/slope is exact using integer products.
    loop {
        r.path[(sum - r.first) as usize] = [c[0], c[1]];
        if sum == last {
            break;
        }
        let mut next = 0;
        let mut j = 1;
        while j < 3 {
            if dn[j] * slope[next] < dn[next] * slope[j] {
                next = j;
            }
            j += 1;
        }
        c[next] += 1;
        dn[next] += UNIT;
        sum += 1;
    }
    r
}

// Verified from Groom.blend's connected Base Color branches. Inputs are
// roughness byte, Multiply percentage, dark and light linear RGB endpoints.
// Insertion replaces the noise ramps for the duplicate Cord/Muscle slots.
static RAMPS: [Ramp; 16] = [
    ramp(99, 27, [33185, 2185, 4718], [139160, 20456, 13479]), // Muscle
    ramp(99, 27, [103846, 63790, 47041], [235003, 207786, 155676]), // Cord
    ramp(99, 0, [79050, 11220, 6885], [155550, 130050, 107100]), // Insertion
    ramp(97, 0, [83583, 2329, 4079], [195879, 21516, 10789]),  // Artery
    ramp(97, 0, [5654, 10084, 22607], [23165, 50508, 90882]),  // Vein
    ramp(97, 0, [46197, 58839, 14740], [137567, 159110, 52295]), // Lymph
    ramp(97, 0, [166108, 76639, 14740], [255000, 180636, 63790]), // Nerve
    ramp(97, 0, [13479, 22607, 10789], [83583, 87188, 16068]), // Bile
    ramp(97, 0, [135985, 58839, 8757], [255000, 184379, 58839]), // Fat
    ramp(82, 11, [122227, 43717, 31145], [176937, 71118, 47041]), // Organ
    ramp(82, 11, [122227, 38240, 24885], [226420, 116385, 78915]), // Bowel
    ramp(82, 11, [128236, 58839, 46197], [224304, 147283, 99851]), // Brain
    ramp(82, 11, [74402, 101173, 97238], [195879, 203771, 173283]), // Cartilage
    ramp(82, 11, [55979, 4718, 8757], [145637, 17942, 16525]), // Heart
    ramp(82, 11, [20456, 3311, 5411], [55044, 8442, 6692]),    // Liver
    ramp(82, 11, [101173, 23730, 27291], [166108, 58839, 55979]), // Lung
];

impl Ramp {
    fn at(&self, q: i32) -> [u8; 3] {
        let sum = q.clamp(self.first, self.last);
        let [r, g] = self.path[(sum - self.first) as usize];
        [r, g, (sum - i32::from(r) - i32::from(g)) as u8]
    }
}

// The capture format leaves [alpha=255, parameter=0] for generated
// samples. A page already using this pattern keeps its original encoding.
pub(super) fn supports(vertices: &[u8]) -> bool {
    let (rows, tail) = vertices.as_chunks::<24>();
    tail.is_empty()
        && (1..=65_536).contains(&rows.len())
        && rows.iter().all(|v| v[19] != 255 || v[21] != 0)
}

// The high bit distinguishes optical classes from opaque ramps. The
// equations are evaluated in GPU first-use order. The initial two rings
// alternate corners of the first strip. Later rings are already ordered.
const OPTICAL: u8 = 128;
fn optic(class: u8, i: usize) -> Option<[u8; 8]> {
    let value = match class {
        2 => [255, 255, 255, 2, 14, 255, 0, 0],
        3 => [18, 37, 34, 3, 97, 255, 0, 0],
        4 => [166, 148, 130, 4, 74, 255, 0, 0],
        5 => {
            let ring = match i {
                0 => 0,
                1 => 1,
                2..512 => usize::from(i.is_multiple_of(2)),
                _ => i / 256,
            };
            let opacity = [0, 37, 58, 79, 100, 118, 132, 139]
                .get(ring)
                .copied()
                .unwrap_or(140);
            [161, 130, 115, 5, 54, 255, 0, opacity]
        }
        6 => [2, 1, 0, 6, 102, 255, 0, 0],
        9 => [255, 255, 255, 9, 3, 255, 0, 0],
        _ => return None,
    };
    Some(value)
}

/// Return the centred ramp coordinate and replace material bytes with
/// [low, corrections, high, 255, profile, 0, 0, 0]. Unrecognised samples
/// pass through in their original form.
fn encode_row(s: &mut [u8; 8]) -> Option<i32> {
    if *s == IVORY {
        *s = IVORY_CODE;
        return Some(0);
    }
    if s[3] != 255 || s[5..] != [255, 0, 0] {
        return None;
    }
    let rgb = [i32::from(s[0]), i32::from(s[1]), i32::from(s[2])];
    let sum = rgb.iter().sum();
    let mut best = i32::MAX;
    let mut coord = None;
    let rough = s[4];
    // Some profiles overlap at the same roughness. Choose the smallest
    // correction that fits two signed nibbles. The profile is a predictor,
    // independent of the anatomical identity carried by the draw.
    for (idx, p) in RAMPS.iter().enumerate() {
        if p.rough != rough {
            continue;
        }
        let [a, b, c] = p.at(sum);
        let dr = rgb[0] - i32::from(a);
        let dg = rgb[1] - i32::from(b);
        let db = rgb[2] - i32::from(c);
        let cost = dr * dr + dg * dg + db * db;
        if cost < best && (-8..8).contains(&dr) && (-8..8).contains(&dg) {
            best = cost;
            coord = Some(sum - p.mid);
            *s = [
                0,
                ((dr & 15) | (dg << 4)) as u8,
                0,
                255,
                idx as u8 + 1,
                0,
                0,
                0,
            ];
            if cost == 0 {
                break;
            }
        }
    }
    coord
}

fn decode_row(s: &mut [u8; 8], coord: i32) -> Result<(), String> {
    if s[6..] != [0, 0] {
        return Err("Invalid tissue parameters".into());
    }
    let p = RAMPS
        .get(usize::from(s[4]) - 1)
        .ok_or("Invalid tissue ramp")?;
    let sum = p.mid + coord;
    let [r, g, _] = p.at(sum);
    let red = i32::from(r) + i32::from((s[1] << 4) as i8 >> 4);
    let green = i32::from(g) + i32::from(s[1] as i8 >> 4);
    let blue = sum - red - green;
    if (red | green | blue) & !255 != 0 {
        return Err("Invalid tissue correction".into());
    }
    *s = [red as u8, green as u8, blue as u8, 255, p.rough, 255, 0, 0];
    Ok(())
}

// Adjacent coordinates on the same ramp are correlated. The fixed
// weights in sixteenths follow the observed per-family correlations in
// the source capture. Every prediction error is stored.
fn predict(profile: u8, previous: i32) -> i32 {
    let weight = match profile {
        1 | 2 => 8,  // Muscle and Cord
        3 => 16,     // Insertion
        4..=9 => 12, // Single noise ramps
        _ => 14,     // Organ family
    };
    (previous * weight + 8) >> 4
}

/// Transform only the final eight bytes of each vertex. Ramp coordinates
/// use a signed low byte, so small negative residuals also have zero high
/// bytes. State resets at each draw and never depends on geometry.
pub(super) fn transform(vertices: &mut [u8], encode: bool) -> Result<(), String> {
    if encode && !supports(vertices) {
        return Err("Unsupported tissue page".into());
    }
    let (rows, tail) = vertices.as_chunks_mut::<24>();
    if !tail.is_empty() || !(1..=65_536).contains(&rows.len()) {
        return Err("Invalid tissue page".into());
    }
    let mut previous = 0;
    let mut profile = 0;
    for (i, row) in rows.iter_mut().enumerate() {
        let sample = &mut row.as_chunks_mut::<8>().0[2];
        let coord = if encode {
            let Some(q) = encode_row(sample) else {
                if let Some(prediction) = optic(sample[3], i)
                    && sample[..7] == prediction[..7]
                {
                    let delta = sample[7].wrapping_sub(prediction[7]);
                    *sample = [delta, 0, 0, 255, OPTICAL | sample[3], 0, 0, 0];
                }
                continue;
            };
            q
        } else {
            if sample[3] != 255 || sample[5] != 0 {
                continue;
            }
            if sample[4] & OPTICAL != 0 {
                if sample[1..3] != [0; 2] || sample[6..] != [0; 2] {
                    return Err("Invalid optical material".into());
                }
                let mut predicted =
                    optic(sample[4] & !OPTICAL, i).ok_or("Unknown optical class")?;
                predicted[7] = predicted[7].wrapping_add(sample[0]);
                *sample = predicted;
                continue;
            }
            // Constant Ivory is roughly two thirds of the viewport.
            if sample[4] == 0 {
                if *sample != IVORY_CODE {
                    return Err("Invalid ivory sample".into());
                }
                *sample = IVORY;
                profile = 0;
                continue;
            }
            i32::from(sample[0] as i8) + (i32::from(sample[2] as i8) << 8)
        };
        let pred = if sample[4] == profile {
            predict(profile, previous)
        } else {
            0
        };
        profile = sample[4];
        if encode {
            previous = coord;
            let delta = coord - pred;
            sample[0] = delta as u8;
            sample[2] = ((delta + 128) >> 8) as u8;
        } else {
            previous = coord + pred;
            decode_row(sample, previous)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(samples: &[[u8; 8]]) -> Vec<u8> {
        let mut vertices = vec![0xA5; samples.len() * 24];
        for (row, sample) in vertices.chunks_exact_mut(24).zip(samples) {
            row[16..].copy_from_slice(sample);
        }
        vertices
    }

    #[test]
    fn optical_classes_and_limbal_order_preserve_local_variations() {
        let mut samples = Vec::new();
        for i in 0..49 * 256 {
            let ring = match i {
                0 => 0,
                1 => 1,
                2..512 => 1 - i % 2,
                _ => i / 256,
            };
            let opacity = [0, 37, 58, 79, 100, 118, 132, 139, 140][ring.min(8)];
            samples.push([161, 130, 115, 5, 54, 255, 0, opacity]);
        }
        samples[365][7] = 19;
        for class in [2, 3, 4, 6, 9] {
            samples.push(optic(class, 0).unwrap());
        }
        let original = page(&samples);
        let mut data = original.clone();
        transform(&mut data, true).unwrap();
        for (i, row) in data.as_chunks::<24>().0.iter().enumerate() {
            assert_eq!(row[20], OPTICAL | samples[i][3]);
            assert_eq!(row[16], if i == 365 { 19 } else { 0 });
        }
        transform(&mut data, false).unwrap();
        assert!(data == original);
        assert!(transform(&mut page(&[[0, 0, 0, 255, OPTICAL | 8, 0, 0, 0]]), false).is_err());
    }

    #[test]
    fn capture_samples_fix_the_wire_format() {
        // Leading samples from the full-detail Cord, Muscle, Insertion
        // and Brain draws. Includes signed fine grain in both channels.
        let source = page(&[
            IVORY,
            [153, 124, 93, 255, 99, 255, 0, 0],
            [150, 123, 92, 255, 99, 255, 0, 0],
            [60, 7, 7, 255, 99, 255, 0, 0],
            [45, 5, 5, 255, 99, 255, 0, 0],
            [156, 130, 107, 255, 99, 255, 0, 0],
            [156, 130, 107, 255, 99, 255, 0, 0],
            [151, 84, 61, 255, 82, 255, 0, 0],
            [158, 88, 64, 255, 82, 255, 0, 0],
        ]);
        let packed = page(&[
            [0, 0, 0, 255, 0, 0, 0, 0],
            [18, 0, 0, 255, 2, 0, 0, 0],
            [4, 15, 0, 255, 2, 0, 0, 0],
            [238, 0, 0, 255, 1, 0, 0, 0],
            [228, 0, 0, 255, 1, 0, 0, 0],
            [148, 0, 1, 255, 3, 0, 0, 0],
            [0, 0, 0, 255, 3, 0, 0, 0],
            [219, 0, 0, 255, 12, 0, 0, 0],
            [9, 241, 0, 255, 12, 0, 0, 0],
        ]);
        let mut draw = source.clone();
        transform(&mut draw, true).unwrap();
        assert_eq!(draw, packed);
        transform(&mut draw, false).unwrap();
        assert_eq!(draw, source);
    }

    #[test]
    fn all_shader_thresholds_generate_their_original_rgb() {
        let mut samples = Vec::new();
        for ramp in &RAMPS {
            let mut previous = ramp.at(ramp.first);
            for q in ramp.first..=ramp.last {
                let rgb = ramp.at(q);
                assert_eq!(q, rgb.map(i32::from).into_iter().sum::<i32>());
                assert!(rgb.iter().zip(previous).all(|(&a, b)| a >= b));
                previous = rgb;
                samples.push([rgb[0], rgb[1], rgb[2], 255, ramp.rough, 255, 0, 0]);
            }
        }
        let source = page(&samples);
        let mut draw = source.clone();
        transform(&mut draw, true).unwrap();
        assert!(draw.chunks_exact(24).all(|v| v[17] == 0 && v[21] == 0));
        transform(&mut draw, false).unwrap();
        assert_eq!(draw, source);
    }

    #[test]
    fn preserve_every_signed_correction_and_extreme_ramp_jump() {
        let cord = &RAMPS[1];
        // Choose a coordinate above the overlapping Insertion ramp.
        let [r, g, b] = cord.at(cord.last - 24).map(i32::from);
        let mut samples = Vec::new();
        for dg in -8..8 {
            for dr in -8..8 {
                samples.push([
                    (r + dr) as u8,
                    (g + dg) as u8,
                    (b - dr - dg) as u8,
                    255,
                    cord.rough,
                    255,
                    0,
                    0,
                ]);
            }
        }
        for sum in [cord.last, cord.first, cord.last] {
            let [r, g, b] = cord.at(sum);
            samples.push([r, g, b, 255, cord.rough, 255, 0, 0]);
        }
        let source = page(&samples);
        let mut draw = source.clone();
        transform(&mut draw, true).unwrap();
        let rows = draw.as_chunks::<24>().0;
        assert!(rows.iter().all(|r| r[20] == 2 && r[21] == 0));
        assert_eq!(rows[0][17], 0x88);
        assert_eq!(rows[255][17], 0x77);
        assert_eq!(rows[257][18], 255);
        assert_eq!(rows[258][18], 1);
        transform(&mut draw, false).unwrap();
        assert_eq!(draw, source);
    }

    #[test]
    fn escape_unknown_channels_and_preserve_reserved_pages() {
        let source = page(&[
            [181, 148, 107, 255, 173, 127, 0, 0],
            [181, 148, 107, 100, 173, 0, 0, 0],
            [255, 0, 255, 255, 99, 255, 0, 0],
            [60, 7, 7, 255, 99, 255, 5, 126],
            [60, 7, 7, 255, 22, 255, 0, 0],
        ]);
        let mut draw = source.clone();
        assert!(supports(&source));
        transform(&mut draw, true).unwrap();
        assert_eq!(draw, source);
        transform(&mut draw, false).unwrap();
        assert_eq!(draw, source);

        let reserved = page(&[IVORY, [4, 2, 1, 255, 99, 0, 0, 0]]);
        let mut draw = reserved.clone();
        assert!(!supports(&draw));
        assert!(transform(&mut draw, true).is_err());
        assert_eq!(draw, reserved);
    }

    #[test]
    fn reject_malformed_pages_and_unrepresentable_colours() {
        for n in [0, 23, 24 * 65_537] {
            let mut bytes = vec![0; n];
            assert!(!supports(&bytes));
            assert!(transform(&mut bytes, false).is_err());
        }
        for sample in [
            [0, 0, 0, 255, 1, 0, 1, 0],     // reserved parameter
            [0, 0, 0, 255, 17, 0, 0, 0],    // unknown ramp
            [1, 0, 0, 255, 0, 0, 0, 0],     // invalid Ivory
            [0, 0, 128, 255, 3, 0, 0, 0],   // negative blue
            [0, 0, 127, 255, 3, 0, 0, 0],   // blue overflow
            [0, 0x80, 0, 255, 15, 0, 0, 0], // negative green
        ] {
            assert!(transform(&mut page(&[sample]), false).is_err());
        }
    }
}
