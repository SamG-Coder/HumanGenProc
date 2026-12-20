//! Orthographic pixel-centre depth for already-projected triangles.
type Point = [f64; 3];

fn cross(a: Point, b: Point, p: Point) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

fn raster(z: &mut [f32], width: usize, tri: [Point; 3]) {
    let [a, b, c] = tri;
    let area = cross(a, b, c);
    if area.abs() < 1e-12 {
        return;
    }
    let bounds = |i: usize, n: usize| {
        let lo = a[i].min(b[i]).min(c[i]) - 0.5;
        let hi = a[i].max(b[i]).max(c[i]) - 0.5;
        (lo.ceil() as usize)..((hi.floor() + 1.0) as usize).min(n)
    };
    let columns = bounds(0, width);
    for y in bounds(1, z.len() / width) {
        for x in columns.clone() {
            let p = [x as f64 + 0.5, y as f64 + 0.5, 0.];
            let wa = cross(b, c, p) / area;
            let wb = cross(c, a, p) / area;
            let wc = cross(a, b, p) / area;
            if wa.min(wb).min(wc) >= -1e-12 {
                let depth = wa * a[2] + wb * b[2] + wc * c[2];
                let slot = &mut z[y * width + x];
                *slot = slot.min(depth as f32);
            }
        }
    }
}

/// # Safety
/// The caller must supply aligned contiguous non-overlapping arrays, zero-based indices,
/// and an exclusive writable z-buffer containing width * height f32 entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn draw(
    z: *mut f32,
    width: usize,
    height: usize,
    vertices: *const Point,
    count: usize,
    faces: *const [u32; 3],
    triangles: usize,
) -> bool {
    if width == 0 || height == 0 || z.is_null() || vertices.is_null() || faces.is_null() {
        return false;
    }
    let Some(size) = width.checked_mul(height) else {
        return false;
    };
    let depth = unsafe { std::slice::from_raw_parts_mut(z, size) };
    let points = unsafe { std::slice::from_raw_parts(vertices, count) };
    let indices = unsafe { std::slice::from_raw_parts(faces, triangles) };
    for face in indices {
        if face.iter().any(|&i| i as usize >= count) {
            return false;
        }
        raster(depth, width, face.map(|i| points[i as usize]));
    }
    true
}

#[test]
fn interpolate_reverse_and_occlude() {
    let mut z = [f32::INFINITY; 16];
    let mut tri = [[0., 0., 1.], [2., 0., 3.], [0., 2., 5.]];
    raster(&mut z, 4, tri);
    assert_eq!(z[0], 2.5);
    assert!(z[5].is_infinite());
    tri.reverse();
    for p in &mut tri {
        p[2] -= 1.0;
    }
    raster(&mut z, 4, tri);
    assert_eq!(z[0], 1.5);
    raster(&mut z, 4, [[0., 0., -2.]; 3]);
    assert_eq!(z[0], 1.5);
}

#[test]
fn clip_and_cover_shared_edge() {
    let mut z = [f32::INFINITY; 4];
    raster(&mut z, 2, [[-1., -1., 1.], [3., -1., 1.], [-1., 3., 1.]]);
    raster(&mut z, 2, [[3., 3., 1.], [3., -1., 1.], [-1., 3., 1.]]);
    assert_eq!(z, [1.; 4]);
}
