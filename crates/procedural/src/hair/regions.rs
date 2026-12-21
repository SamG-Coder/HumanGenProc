use super::surface::{Face, smooth};
use glam::DVec3;

#[derive(Clone, Copy)]
enum Zone {
    Chest,
    Abdomen,
    Shoulders,
    UpperBack,
    LowerBack,
    Underarms,
    UpperArms,
    Forearms,
    Hands,
    Thighs,
    LowerLegs,
    Feet,
    Cheeks,
    Jaw,
    Lip,
    Fine,
}

use Zone::*;

pub(super) struct Region {
    zone: Zone,
    pub name: &'static str,
    pub pool: usize,
    pub coarse: f32,
    pub length: f64,
    pub diameter: f64,
    pub pigment: f32,
    rate: f64,
    pub scatter: u64,
    pub guides: u64,
}

// Regional controls from research/hair.csv. The last two columns are counts
// of seed-511 draws before scattering and before sampling barycentrics.
// Independent starts let optional beard banks be skipped entirely and keep
// later regions stable if a changed surface affects Poisson draw counts.
macro_rules! region {
    ($zone:ident, $name:literal, $pool:literal, $rate:literal, $coarse:literal,
     $length:literal, $diam:literal, $pigment:literal, $scatter:literal, $guides:literal) => {
        Region {
            zone: $zone,
            name: $name,
            pool: $pool,
            rate: $rate,
            coarse: $coarse,
            length: $length,
            diameter: $diam,
            pigment: $pigment,
            scatter: $scatter,
            guides: $guides,
        }
    };
}

#[rustfmt::skip]
pub(super) const REGIONS: [Region;16]=[
    region!(Chest, "Chest", 22025, 22., 40., 16., 0.068, 0.60, 0, 30528),
    region!(Abdomen, "Abdomen", 13310, 22., 38., 13., 0.061, 0.58, 277395, 297200),
    region!(Shoulders, "Shoulders", 15911, 32., 10., 8., 0.049, 0.45, 446422, 465663),
    region!(UpperBack, "Upper back", 34708, 29., 9., 9., 0.052, 0.48, 644143, 682495),
    region!(LowerBack, "Lower back", 37058, 29., 7., 8., 0.047, 0.49, 1071510, 1113779),
    region!(Underarms, "Underarms", 1397, 22., 69., 18., 0.074, 0.67, 1529223, 1531603),
    region!(UpperArms, "Upper arms", 47610, 32., 13., 10., 0.051, 0.54, 1547266, 1602390),
    region!(Forearms, "Forearms", 16866, 18., 50., 14., 0.061, 0.57, 2136297, 2163227),
    region!(Hands, "Hand backs", 3475, 18., 25., 6., 0.050, 0.51, 2352564, 2359096),
    region!(Thighs, "Thighs", 36547, 17., 42., 16., 0.064, 0.56, 2398042, 2445991),
    region!(LowerLegs, "Lower legs", 40324, 14., 65., 16., 0.071, 0.60, 2855692, 2911861),
    region!(Feet, "Foot tops", 3732, 14., 33., 7., 0.054, 0.56, 3363920, 3370851),
    region!(Cheeks, "Cheeks", 3067, 42., 70., 3.4, 0.089, 0.64, 3412660, 3422212),
    region!(Jaw, "Jaw and chin", 2636, 47., 86., 4., 0.095, 0.68, 3456574, 3466000),
    region!(Lip, "Upper lip", 280, 48., 80., 3.8, 0.090, 0.64, 3495596, 3496876),
    region!(Fine, "Fine facial hair", 1246, 62., 0., 3., 0.052, 0.28, 3500015, 3504448),
];

fn window(q: f64, low: f64, high: f64, pad: f64) -> f64 {
    smooth((q - low) / pad) * smooth((high - q) / pad)
}

impl Region {
    pub fn beard(&self) -> bool {
        matches!(self.zone, Cheeks | Jaw | Lip)
    }

    pub fn intensity(&self, face: &Face) -> f64 {
        let DVec3 { x, y, z } = face.centre;
        let a = x.abs();
        let side = face.normal.x * x.signum();
        let ny = face.normal.y;
        let torso = !(face.arm || face.leg) && z > 945. && z < 1450.;
        let facial = !(face.arm || face.leg) && y < -64. && ny < -0.12;
        let front = || smooth((-ny + 0.18) / 0.52);
        let back = || smooth((ny + 0.18) / 0.52);
        let mask = match self.zone {
            Chest if torso => front() * window(z, 1160., 1435., 53.) * smooth((181. - a) / 80.),
            Abdomen if torso => {
                front() * window(z, 949., 1200., 37.) * (0.27 + 0.73 * (-(a / 66.).powi(2)).exp())
            }
            Shoulders if !face.leg || face.arm => {
                window(z, 1350., 1464., 37.) * window(a, 119., 262., 60.)
            }
            UpperBack if torso => back() * window(z, 1170., 1428., 55.),
            LowerBack if torso => back() * window(z, 955., 1210., 54.),
            Underarms if face.arm => window(z, 1190., 1355., 42.) * smooth((-side - 0.32) / 0.55),
            UpperArms if face.arm => window(z, 1040., 1398., 41.) * (0.62 + 0.38 * side),
            Forearms if face.arm => window(z, 812., 1090., 45.) * (0.65 + 0.35 * side),
            Hands if face.arm => window(z, 687., 836., 38.) * smooth((side - 0.3) / 0.55),
            Thighs if face.leg => window(z, 390., 615., 30.),
            LowerLegs if face.leg => window(z, 68., 430., 46.),
            Feet if face.leg => {
                window(z, 10., 89., 17.)
                    * smooth((face.normal.z - 0.28) / 0.5)
                    * window(y, -192., -52., 32.)
            }
            Cheeks if facial => window(z, 1528., 1582., 11.) * window(a, 29., 70., 9.),
            Jaw if facial => window(z, 1503., 1537., 8.) * smooth((61. - a) / 15.),
            Lip if facial => window(z, 1546., 1555., 2.) * window(a, 2., 30., 6.),
            Fine if facial => window(z, 1560., 1590., 10.) * window(a, 27., 64., 9.),
            _ => return 0.,
        };
        let amount = if self.beard() { 65. } else { 74. };
        mask.clamp(0., 1.) * self.rate * face.area / 100. * (100. / amount)
    }

    pub fn flow(&self, face: &Face) -> DVec3 {
        let s = face.centre.x.signum();
        match self.zone {
            Chest => DVec3::new(s * (0.4 + 0.38 * (face.centre.z * 0.03).sin()), 0., -0.7),
            Abdomen => DVec3::new(-s * 0.32, 0., -1.),
            Shoulders => DVec3::new(s, 0., -0.8),
            UpperBack => DVec3::new(0.35 * s, 0., -1.),
            LowerBack => DVec3::new(-0.3 * s, 0., -1.),
            Underarms | Jaw => DVec3::NEG_Z,
            UpperArms | Forearms => DVec3::new(0.28 * s, 0.3 * face.normal.x * s, -1.),
            Hands => DVec3::new(0.5 * s, 0., -1.),
            Thighs => DVec3::new(0.32 * s, 0., -1.),
            LowerLegs => DVec3::new(-0.14 * s, 0., -1.),
            Feet => DVec3::new(0., -1., -0.2),
            Cheeks => DVec3::new(-s * 0.23, 0., -1.),
            Lip => DVec3::new(0.4 * s, 0., -1.),
            Fine => DVec3::new(-s * 0.2, 0., -1.),
        }
    }
}
