//! Facets and localized attachments of the original estimated bones.
use super::Bone;
use glam::DVec3;

pub(super) fn relief(bone: Bone, q: DVec3) -> (f64, f64) {
    let [x, y, _] = q.to_array();
    let mut disp = 0.;
    let mut free = 1.;
    let g = |a, b, c, u, v, w| {
        let v = (q - DVec3::new(a, b, c)) / DVec3::new(u, v, w);
        (-v.length_squared()).exp()
    };
    // Recessed center, raised lip and attachment groove.
    let facet = |ax: usize, center: [f64; 3], radii: [f64; 2], t: f64, angle: f64| {
        let d = q - DVec3::from_array(center);
        let [a, b, c] = [d[ax], d[(ax + 1) % 3], d[(ax + 2) % 3]];
        let (sin, cos) = angle.sin_cos();
        let r = (((b * cos + c * sin) / radii[0]).powi(2)
            + ((c * cos - b * sin) / radii[1]).powi(2))
        .sqrt();
        let mask = (-(a / t).powi(4)).exp();
        let freedom = 1. - 0.90 * mask * (-r.powi(6)).exp();
        let offset = mask
            * (-0.43 * (-r.powi(4)).exp() + 0.35 * (-((r - 0.91) / 0.14).powi(2)).exp()
                - 0.84 * (-((r - 1.19) / 0.17).powi(2)).exp());
        (offset, freedom)
    };
    match bone {
        Bone::Talus => {
            // boundary ridges trochlea, sulcus tali, lateral and medial malleolar articulation
            disp += 0.9 * g(55.0, -15.0, 72.0, 16.0, 1.9, 5.0)
                - 2.35 * g(55.0, -17.0, 62.0, 13.0, 3.0, 5.0)
                - 1.17 * g(63.0, -17.0, 55.0, 6.0, 4.0, 7.0)
                - 1.55 * g(65.0, -12.0, 46.0, 9.0, 3.0, 6.0);
            disp += 0.36 * g(65.0, 0.0, 76.0, 1.9, 16.0, 4.0)
                + 0.45 * g(45.0, 0.0, 76.0, 1.7, 15.0, 5.0);
            disp -= 0.7 * g(39.0, -12.0, 55.0, 4.0, 4.0, 6.0);
            disp += 1.55 * g(60.0, 22.0, 54.0, 4.0, 5.0, 4.0);
            let (offset, mask) = facet(0, [71.0, 0.0, 64.0], [13.0, 9.0], 6.0, -0.22);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(0, [42.0, -2.0, 69.0], [11.0, 7.0], 4.0, 0.08);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(2, [59.0, 6.0, 46.0], [14.0, 11.0], 4.0, 0.25);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(1, [47.0, -34.0, 52.0], [9.0, 14.0], 5.0, 0.19);
            disp += offset;
            free *= mask;
            free *= 1.0 - 0.93 * g(55.0, 0.0, 75.0, 20.0, 18.0, 7.0);
        }
        Bone::Calcaneus => {
            // concave lateral wall above peroneal trochlea and laterally oblique ridge,
            // plantar heel processes, inferomedial tendon groove, Achilles insertion area
            disp -= 4.6 * g(78.0, 17.0, 26.0 + 0.23 * (y - 17.0), 10.0, 19.0, 7.0);
            disp += 2.05 * g(79.0, 11.0, 17.0 + 0.28 * y, 12.0, 21.0, 2.5);
            disp +=
                1.1 * g(83.0, 0.0, 28.0, 6.0, 6.0, 2.0) - 0.95 * g(82.0, 0.0, 25.0, 4.0, 9.0, 1.8);
            disp -= 2.0 * g(43.0, 17.0, 20.0, 7.0, 13.0, 11.0)
                + 1.3 * g(42.0, -4.0, 32.0, 3.0, 13.0, 4.0);
            disp += 1.35 * g(53.0, 57.0, 22.0, 14.0, 4.0, 6.0)
                - 0.86 * g(55.0, 57.0, 31.0, 16.0, 4.0, 2.5);
            disp -= 1.1 * g(59.0, 40.0, 4.0, 4.0, 14.0, 4.0)
                + 1.6 * g(68.0, -7.0, 36.0, 12.0, 3.0, 5.0);
            let (offset, mask) = facet(2, [59.0, 6.0, 43.0], [14.0, 11.0], 5.0, 0.25);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(2, [45.0, -4.0, 42.0], [8.0, 7.0], 4.0, 0.0);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(1, [74.0, -29.0, 25.0], [11.0, 12.0], 5.0, 0.41);
            disp += offset;
            free *= mask;
        }
        Bone::Navicular => {
            // three separate anterior facet rims, posterior socket and navicular tuberosity
            let (offset, mask) = facet(1, [37.0, -48.0, 43.0], [10.0, 9.0], 4.0, 0.24);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(1, [53.0, -47.0, 46.0], [8.0, 6.0], 4.0, 0.1);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(1, [64.0, -45.0, 41.0], [8.0, 6.0], 4.0, 0.33);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(1, [47.0, -34.0, 50.0], [10.0, 15.0], 6.0, 0.19);
            disp += offset;
            free *= mask;
            disp += 2.2 * g(27.0, -39.0, 33.0, 7.0, 5.0, 6.0)
                - 1.65 * g(51.0, -39.0, 56.0, 10.0, 6.0, 4.0)
                + 1.2 * g(65.0, -38.0, 53.0, 7.0, 4.0, 6.0);
            disp -= 0.93 * g(47.0, -38.0, 35.0, 13.0, 2.0, 5.0);
        }
        Bone::Cuboid => {
            // plantar peroneal groove and ridge, distinct distal metatarsal planes
            let (offset, mask) = facet(1, [81.0, -63.0, 30.0], [9.0, 6.6], 4.0, 0.08);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(1, [94.0, -59.0, 24.0], [8.0, 7.0], 5.0, 0.27);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(1, [74.0, -31.0, 25.0], [11.0, 12.0], 5.0, 0.41);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(0, [70.0, -52.0, 34.0], [7.0, 8.0], 4.0, 0.0);
            disp += offset;
            free *= mask;
            disp -= 1.7 * g(99.0, -49.0, 26.0, 6.0, 9.0, 9.0)
                + 3.5 * g(89.0, -46.0, 39.0, 8.0, 8.0, 6.0);
            disp += 1.7 * g(96.0, -42.0, 14.0, 7.0, 3.0, 5.0)
                - 1.22 * g(86.0, -52.0 + 0.24 * (x - 88.0), 17.0, 16.0, 2.7, 6.0);
            disp += 1.05 * g(90.0, -54.0, 39.0, 13.0, 3.0, 5.0);
        }
        Bone::Medial => {
            let (offset, mask) = facet(1, [38.0, -78.0, 39.0], [13.0, 8.0], 4.0, 0.18);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(1, [37.0, -51.0, 43.0], [11.0, 9.0], 4.0, 0.24);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(0, [46.0, -64.0, 46.0], [8.0, 7.0], 4.0, 0.0);
            disp += offset;
            free *= mask;
            disp += 1.4 * g(27.0, -68.0, 29.0, 5.0, 6.0, 6.0)
                - 1.95 * g(27.0, -63.0, 42.0, 7.0, 8.0, 7.0);
            disp -= 2.08 * g(39.0, -63.0, 55.0, 9.0, 7.0, 5.0)
                + 1.5 * g(43.0, -64.0, 26.0, 5.0, 6.0, 5.0);
            disp += 1.5 * g(35.0, -72.0, 53.0, 6.0, 4.0, 6.0);
        }
        Bone::Intermediate => {
            let (offset, mask) = facet(1, [55.0, -66.0, 45.0], [9.0, 5.2], 4.0, -0.12);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(1, [53.0, -49.0, 46.0], [8.0, 5.4], 4.0, 0.11);
            disp += offset;
            free *= mask;
            disp -= 1.8 * g(54.0, -57.0, 55.0, 7.0, 4.0, 5.0)
                + 1.1 * g(48.0, -58.0, 41.0, 6.0, 4.0, 6.0);
            disp += 1.0 * g(57.0, -62.0, 53.0, 5.0, 4.0, 4.0)
                - 1.25 * g(56.0, -59.0, 34.0, 3.0, 6.0, 4.0);
        }
        Bone::Lateral => {
            let (offset, mask) = facet(1, [68.0, -68.0, 39.0], [10.0, 6.2], 4.0, -0.05);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(1, [64.0, -47.0, 41.0], [8.0, 6.0], 4.0, 0.33);
            disp += offset;
            free *= mask;
            let (offset, mask) = facet(0, [69.0, -51.0, 34.0], [7.0, 7.0], 3.0, 0.0);
            disp += offset;
            free *= mask;
            disp -= 2.1 * g(66.0, -57.0, 51.0, 6.0, 5.0, 5.0)
                + 1.7 * g(63.0, -56.0, 27.0, 5.0, 5.0, 5.0);
            disp += 1.38 * g(68.0, -64.0, 49.0, 5.0, 3.0, 4.0)
                + 0.68 * g(68.0, -57.0, 25.0, 5.0, 6.0, 3.0);
        }
    }
    (disp, free)
}
