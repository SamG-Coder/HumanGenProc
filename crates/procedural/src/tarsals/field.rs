//! PSN511/model/tarsals.py - signed fields in millimetres.
use super::Bone;
use glam::Vec3;

fn union(a: f32, b: f32, k: f32) -> f32 {
    a.min(b) - (k - (a - b).abs()).max(0.).powi(2) / (4. * k)
}
pub(super) fn cut(a: f32, b: f32, k: f32) -> f32 {
    -union(-a, b, k)
}
fn meet(a: f32, b: f32, k: f32) -> f32 {
    -union(-a, -b, k)
}

fn ellipsoid(p: Vec3, center: [f32; 3], radii: [f32; 3], exponent: f32) -> f32 {
    let r = Vec3::from_array(radii);
    let v = ((p - Vec3::from_array(center)) / r).abs();
    let norm = if exponent == 2. {
        v.length()
    } else {
        (v.x.powf(exponent) + v.y.powf(exponent) + v.z.powf(exponent)).powf(1. / exponent)
    };
    (norm - 1.) * r.min_element()
}
fn rounded_box(p: Vec3, center: [f32; 3], radii: [f32; 3], round: f32) -> f32 {
    let d = (p - Vec3::from_array(center)).abs() - Vec3::from_array(radii) + round;
    d.max(Vec3::ZERO).length() + d.max_element().min(0.) - round
}

pub(super) fn distance(bone: Bone, p: Vec3) -> f32 {
    let [x, y, z] = p.to_array();
    match bone {
        Bone::Talus => {
            // domed trochlea, anterior flare and central sulcus
            let dome = 75.3
                - 0.018 * (y + 1.).powi(2)
                - 0.006 * (x - 55.).powi(2)
                - 1.3 * (-((x - 55.) / 6.).powi(2)).exp();
            let a = rounded_box(p, [55.0, 1.0, 59.0], [16.2 - 0.114 * y, 18.0, 16.0], 5.0);
            let a = meet(a, z - dome, 2.8);
            let a = meet(a, 46.0 + 0.12 * y - z, 2.0);
            // posterior process and FHL sulcus
            let a = union(
                a,
                ellipsoid(p, [54.0, 16.0, 53.0], [12.0, 9.0, 7.0], 2.),
                3.0,
            );
            let a = cut(
                a,
                ellipsoid(p, [51.0, 25.0, 54.0], [3.0, 6.0, 13.0], 2.),
                1.4,
            );
            let a = union(
                a,
                ellipsoid(p, [70.0, 0.0, 54.0], [8.0, 11.0, 7.0], 2.),
                3.0,
            );
            let a = union(
                a,
                ellipsoid(p, [53.0, -13.0, 53.0], [14.0, 16.0, 10.0], 2.),
                4.0,
            );
            let a = union(
                a,
                ellipsoid(p, [48.0, -23.0, 51.0], [16.0, 12.0, 10.8], 2.35),
                3.0,
            );
            let a = cut(
                a,
                ellipsoid(p, [69.0, -15.0, 43.0], [13.0, 7.0, 7.0], 2.),
                1.4,
            );
            cut(
                a,
                rounded_box(p, [30.0, -3.0, 71.0], [12.8, 16.0, 10.0], 5.0),
                2.8,
            )
        }
        Bone::Calcaneus => {
            // calcaneal body, tuber and plantar tubercles
            let a = ellipsoid(
                p,
                [61.0 + 0.155 * (20.0 - y), 21.0, 21.0 - 0.12 * (y - 20.0)],
                [17.0, 37.8, 18.0],
                2.7,
            );
            let a = union(
                a,
                ellipsoid(p, [56.0, 46.0, 20.0], [17.5, 14.0, 19.0], 2.45),
                5.0,
            );
            let a = union(
                a,
                ellipsoid(p, [47.0, 42.0, 8.0], [9.0, 13.0, 8.0], 2.),
                4.0,
            );
            let a = union(
                a,
                ellipsoid(p, [66.0, 42.0, 8.0], [7.0, 10.0, 6.0], 2.),
                3.0,
            );
            let a = cut(
                a,
                ellipsoid(p, [55.0, 34.0, 45.0], [25.0, 11.0, 9.0], 2.),
                1.4,
            );
            // subtalar posterior facet, medial shelf, peroneal shelf
            let a = union(
                a,
                rounded_box(p, [61.0, 8.0, 36.0], [15.0, 16.0, 11.0], 6.0),
                4.0,
            );
            let a = union(
                a,
                ellipsoid(p, [45.0, -3.0, 36.0], [11.0, 11.0, 5.6], 2.45),
                4.0,
            );
            let a = cut(
                a,
                ellipsoid(p, [44.0, -2.0, 28.0], [5.0, 17.0, 4.0], 2.),
                1.4,
            );
            let a = union(
                a,
                ellipsoid(p, [80.0, 1.0, 29.0], [6.0, 10.0, 4.0], 2.),
                3.0,
            );
            let a = union(
                a,
                rounded_box(
                    p,
                    [74.0 - 0.19 * (y + 15.0), -15.0, 25.0],
                    [14.0, 17.0, 13.0],
                    6.0,
                ),
                4.0,
            );
            let a = union(
                a,
                ellipsoid(p, [65.0, -19.0, 35.0], [10.0, 10.0, 6.0], 2.),
                4.0,
            );
            let a = cut(
                a,
                ellipsoid(p, [71.0, -11.0, 43.0], [13.0, 5.0, 7.0], 2.),
                1.4,
            );
            meet(a, -30.0 - y + 0.16 * (x - 73.0), 2.0)
        }
        Bone::Navicular => {
            let a = rounded_box(
                p,
                [49.0, -38.0 + 0.12 * (x - 48.0), 45.0 - 0.18 * (x - 50.0)],
                [21.0 + 0.1 * (z - 45.0), 10.0, 11.0],
                6.0,
            );
            let a = union(
                a,
                ellipsoid(p, [31.0, -38.0, 36.0], [8.0, 9.0, 8.0], 2.),
                4.0,
            );
            let a = cut(
                a,
                ellipsoid(p, [48.0, -23.0, 51.0], [18.0, 14.0, 12.8], 2.35),
                1.4,
            );
            meet(a, -49.0 - y + 0.11 * (x - 48.0), 2.0)
        }
        Bone::Cuboid => {
            let a = rounded_box(
                p,
                [
                    85.0 + 0.18 * (-y - 47.0),
                    -47.0 + 0.24 * (x - 85.0),
                    27.0 - 0.29 * (x - 85.0),
                ],
                [15.6, 18.0, 12.0],
                5.0,
            );
            let a = union(
                a,
                ellipsoid(p, [87.0, -43.0, 17.0], [16.0, 7.0, 7.0], 2.),
                3.0,
            );
            let a = cut(
                a,
                ellipsoid(
                    p,
                    [88.0, -52.0 + 0.26 * (x - 88.0), 13.0],
                    [22.0, 4.0, 5.0],
                    2.,
                ),
                1.4,
            );
            let a = union(
                a,
                ellipsoid(p, [79.0, -33.0, 30.0], [11.0, 7.0, 10.0], 2.),
                2.0,
            );
            meet(a, -63.5 - y + 0.35 * (x - 82.0), 2.0)
        }
        Bone::Medial => {
            let a = rounded_box(
                p,
                [36.0 + 0.1 * (-y - 62.0), -63.0, 39.0 - 0.1 * (y + 60.0)],
                [10.4 - 0.14 * (z - 39.0), 16.0, 16.0],
                5.0,
            );
            let a = union(
                a,
                ellipsoid(p, [32.0, -57.0, 27.0], [9.0, 9.0, 7.0], 2.),
                3.0,
            );
            let a = cut(
                a,
                ellipsoid(p, [24.0, -68.0, 42.0], [5.0, 8.0, 8.0], 2.),
                1.4,
            );
            meet(a, -78.5 - y, 1.0)
        }
        Bone::Intermediate => {
            let a = rounded_box(
                p,
                [53.0 + 0.13 * (-y - 55.0), -57.0, 44.0],
                [7.0 + 0.16 * (z - 44.0), 10.5, 11.0],
                3.0,
            );
            meet(a, -66.5 - y, 1.0)
        }
        Bone::Lateral => {
            let a = rounded_box(
                p,
                [66.0 + 0.12 * (-y - 55.0), -56.0, 38.0],
                [8.0 + 0.14 * (z - 38.0), 13.0, 13.0],
                3.8,
            );
            meet(a, -68.5 - y, 1.0)
        }
    }
}
