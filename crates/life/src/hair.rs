//! Body groom guides from the pinned Blender assembly, REST 240.
//! Arc statistics use source millimetres, rounded to one nanometre.
//! See docs/hair-step.md for derivation and interpretation.

#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Region {
    pub name: &'static str,
    pub active: usize,
    pub points: usize,
    pub mean_mm: f64,
    pub max_mm: f64,
}

pub const REGIONS: &[Region] = &[
    Region {
        name: "Abdomen",
        active: 9887,
        points: 7,
        mean_mm: 6.343700,
        max_mm: 25.969496,
    },
    Region {
        name: "Brow L",
        active: 408,
        points: 9,
        mean_mm: 6.970177,
        max_mm: 11.629566,
    },
    Region {
        name: "Brow R",
        active: 424,
        points: 9,
        mean_mm: 6.978048,
        max_mm: 10.482580,
    },
    Region {
        name: "Chest",
        active: 16360,
        points: 7,
        mean_mm: 8.220313,
        max_mm: 34.411540,
    },
    Region {
        name: "Fine facial hair",
        active: 930,
        points: 7,
        mean_mm: 0.436765,
        max_mm: 0.815576,
    },
    Region {
        name: "Foot tops",
        active: 2742,
        points: 7,
        mean_mm: 3.108451,
        max_mm: 13.287138,
    },
    Region {
        name: "Forearms",
        active: 12496,
        points: 7,
        mean_mm: 8.382334,
        max_mm: 29.151797,
    },
    Region {
        name: "Hand backs",
        active: 2538,
        points: 7,
        mean_mm: 2.320129,
        max_mm: 11.521403,
    },
    Region {
        name: "Lower back",
        active: 27426,
        points: 7,
        mean_mm: 1.686096,
        max_mm: 16.778458,
    },
    Region {
        name: "Lower lashes L",
        active: 78,
        points: 10,
        mean_mm: 4.288656,
        max_mm: 6.095316,
    },
    Region {
        name: "Lower lashes R",
        active: 78,
        points: 10,
        mean_mm: 4.172295,
        max_mm: 6.023377,
    },
    Region {
        name: "Lower legs",
        active: 29857,
        points: 7,
        mean_mm: 11.732569,
        max_mm: 35.448826,
    },
    Region {
        name: "Shoulders",
        active: 11844,
        points: 7,
        mean_mm: 1.933585,
        max_mm: 15.614841,
    },
    Region {
        name: "Thighs",
        active: 27015,
        points: 7,
        mean_mm: 8.518280,
        max_mm: 34.545285,
    },
    Region {
        name: "Underarms",
        active: 1026,
        points: 7,
        mean_mm: 13.735037,
        max_mm: 37.507370,
    },
    Region {
        name: "Upper arms",
        active: 35265,
        points: 7,
        mean_mm: 2.642142,
        max_mm: 22.097151,
    },
    Region {
        name: "Upper back",
        active: 25756,
        points: 7,
        mean_mm: 2.061348,
        max_mm: 18.740294,
    },
    Region {
        name: "Upper lashes L",
        active: 125,
        points: 10,
        mean_mm: 7.332063,
        max_mm: 10.538728,
    },
    Region {
        name: "Upper lashes R",
        active: 125,
        points: 10,
        mean_mm: 7.141870,
        max_mm: 10.645904,
    },
];

/// Trim one complete, unthinned body region from the evaluated assembly.
/// Reapply each edit to the original posed guides, never the previous preview.
pub fn trim(
    region: &str,
    points: usize,
    positions: &mut [[f32; 3]],
    radii: &mut [f32],
    limit_mm: f64,
) -> Result<usize, &'static str> {
    let spec = REGIONS
        .iter()
        .find(|r| r.name == region)
        .ok_or("Unknown body hair region")?;
    if points != spec.points || positions.len() != spec.active * spec.points {
        return Err("Incomplete or mismatched Blender guide bank");
    }
    trim_guides(points, positions, radii, limit_mm)
}

fn segment_m(a: [f32; 3], b: [f32; 3]) -> f64 {
    let delta = |i: usize| f64::from(a[i]) - f64::from(b[i]);
    (delta(0).powi(2) + delta(1).powi(2) + delta(2).powi(2)).sqrt()
}

fn interpolate(a: f32, b: f32, t: f64) -> f32 {
    (f64::from(a) + (f64::from(b) - f64::from(a)) * t) as f32
}

/// Return the number of shortened guides. Positions and radii are in metres.
/// Keep root order, point stride and all uncut samples. The final cut point
/// and its radius repeat to the end of the stride. Skip this padding when
/// building ribbon tangents and omit collapsed guides entirely at zero.
pub fn trim_guides(
    points: usize,
    positions: &mut [[f32; 3]],
    radii: &mut [f32],
    limit_mm: f64,
) -> Result<usize, &'static str> {
    if !limit_mm.is_finite() || limit_mm < 0.0 {
        return Err("Expected a nonnegative finite trim length in mm");
    }
    if !(2..=32).contains(&points)
        || positions.len() != radii.len()
        || !positions.len().is_multiple_of(points)
    {
        return Err("Invalid guide layout");
    }
    // Match assembly and GPU import bounds and reject before any mutation.
    if positions
        .iter()
        .flatten()
        .any(|x| !x.is_finite() || x.abs() >= 5.0)
        || radii.iter().any(|r| !(0.0..=0.00025).contains(r))
    {
        return Err("Invalid guide position or radius");
    }
    let mut changed = 0;
    for (strand, widths) in positions
        .chunks_exact_mut(points)
        .zip(radii.chunks_exact_mut(points))
    {
        let mut remaining = limit_mm / 1000.0;
        for i in 1..points {
            let a = strand[i - 1];
            let b = strand[i];
            let length = segment_m(a, b);
            if length > remaining {
                let fraction = remaining / length;
                let tip = std::array::from_fn(|j| interpolate(a[j], b[j], fraction));
                let radius = interpolate(widths[i - 1], widths[i], fraction);
                strand[i..].fill(tip);
                widths[i..].fill(radius);
                changed += 1;
                break;
            }
            remaining -= length;
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_body_matches_blender_registry() {
        let table = include_str!("../../../research/hair.csv");
        assert_eq!(REGIONS.len(), 19);
        assert_eq!(REGIONS.iter().map(|r| r.active).sum::<usize>(), 204_380);
        assert_eq!(
            REGIONS.iter().map(|r| r.active * r.points).sum::<usize>(),
            1_433_542
        );
        for line in table.lines().skip(1) {
            let cols: Vec<_> = line.split(',').collect();
            let active = cols[2].parse::<usize>().unwrap();
            let region = REGIONS.iter().find(|r| r.name == cols[0]);
            if active == 0 {
                assert!(region.is_none());
            } else {
                let r = region.unwrap();
                assert_eq!(r.active, active);
                assert_eq!(r.points, cols[3].parse::<usize>().unwrap());
                assert!(r.mean_mm > 0.0 && r.max_mm >= r.mean_mm);
            }
        }
    }

    #[test]
    fn cut_follows_bend_and_interpolates_taper_without_changing_neighbour() {
        let mut p = [
            [0.; 3],
            [0.002, 0., 0.],
            [0.002, 0.004, 0.],
            [0., 0.004, 0.],
            [1.; 3],
            [1.; 3],
            [1., 1., 1.001],
            [1., 1., 1.002],
        ];
        let mut r = [0.0001, 0.00008, 0.00004, 0., 0.0001, 0.0001, 0.00004, 0.];
        let before = (p, r);
        assert_eq!(trim_guides(4, &mut p, &mut r, 4.), Ok(1));
        assert_eq!(&p[..2], &before.0[..2]);
        assert!((p[2][1] - 0.002).abs() < 1e-9);
        assert_eq!(p[2][0], 0.002);
        assert!((r[2] - 0.00006).abs() < 1e-10);
        assert_eq!((p[2], r[2]), (p[3], r[3]));
        assert_eq!((&p[4..], &r[4..]), (&before.0[4..], &before.1[4..]));
        assert_eq!(trim_guides(4, &mut p, &mut r, 0.), Ok(2));
        assert_eq!(
            p,
            [
                [0.; 3], [0.; 3], [0.; 3], [0.; 3], [1.; 3], [1.; 3], [1.; 3], [1.; 3]
            ]
        );
    }

    #[test]
    fn rejects_invalid_bank_before_mutation() {
        let mut p = [[0.; 3], [0.01; 3], [1.; 3], [2.; 3]];
        let before = p;
        let mut r = [0.00005; 4];
        for limit in [-1., f64::INFINITY, f64::NAN] {
            assert!(trim_guides(2, &mut p, &mut r, limit).is_err());
        }
        assert!(trim("Chest", 2, &mut p, &mut r, 2.).is_err());
        assert!(trim("Cheeks", 2, &mut p, &mut r, 2.).is_err());
        assert!(trim_guides(0, &mut p, &mut r, 1.).is_err());
        assert!(trim_guides(3, &mut p, &mut r, 1.).is_err());
        r[3] = -1.;
        assert!(trim_guides(2, &mut p, &mut r, 1.).is_err());
        assert_eq!(before, p);
        assert_eq!(r[0], 0.00005);
    }
}
