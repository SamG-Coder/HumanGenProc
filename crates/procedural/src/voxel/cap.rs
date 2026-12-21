//! Triangulate the planar ends of the source lofts by ear clipping.
//! A consistent traversal is important even on planar caps since the
//! voxel distances depend on the exact single-precision triangle planes.

use crate::Surface;
use glam::DVec3;

pub(crate) fn close(mesh: &mut Surface, mut ring: Vec<u32>) {
    let point = |i: u32| DVec3::from(mesh.vertices[i as usize].map(f64::from));
    let normal = ring
        .iter()
        .enumerate()
        .map(|(i, &v)| point(v).cross(point(ring[(i + 1) % ring.len()])))
        .sum::<DVec3>();
    let orientation = |a, b, c| (point(b) - point(a)).cross(point(c) - point(a)).dot(normal);
    let corner = |ring: &[u32], i: usize| {
        let n = ring.len();
        [ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]]
    };
    let mut cursor = 0;
    let mut forward = true;
    while ring.len() > 3 {
        let n = ring.len();
        let advance = |i: usize, forward| (i + if forward { 1 } else { n - 1 }) % n;
        let mut attempts = 0;
        loop {
            let [a, b, c] = corner(&ring, cursor);
            if orientation(a, b, c) > 0.
                && !ring.iter().any(|&p| {
                    ![a, b, c].contains(&p)
                        && orientation(a, b, p) >= 0.
                        && orientation(b, c, p) >= 0.
                        && orientation(c, a, p) >= 0.
                })
            {
                mesh.triangles.push([a, b, c]);
                break;
            }
            cursor = advance(cursor, forward);
            attempts += 1;
            assert!(attempts < n, "non-simple loft cap");
        }
        ring.remove(cursor);
        // Walk past the adjacent corner to keep the triangles balanced.
        // At a reflex corner, step beyond it and turn around.
        let n = ring.len();
        cursor = (cursor + if forward { 1 } else { n - 2 }) % n;
        let [a, b, c] = corner(&ring, cursor);
        if orientation(a, b, c) <= 0. {
            cursor = (cursor + if forward { 1 } else { n - 1 }) % n;
            forward = !forward;
        }
    }
    mesh.triangles.push([ring[0], ring[1], ring[2]]);
}
