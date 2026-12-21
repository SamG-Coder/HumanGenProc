use glam::Vec3;

fn longest(extent: Vec3) -> usize {
    if extent.x > extent.y && extent.x > extent.z {
        0
    } else if extent.y > extent.z {
        1
    } else {
        2
    }
}

// Spatially partition face centres. The order of leaf allocation matters
// when one child stops subdividing before the other.
fn split(
    order: &mut [u32],
    start: usize,
    node: usize,
    centers: &[Vec3],
    root: Option<(Vec3, Vec3)>,
    leaves: &mut Vec<std::ops::Range<usize>>,
) {
    if order.len() <= 2500 {
        leaves[node] = start..start + order.len();
        return;
    }
    let (lo, hi) = root.unwrap_or_else(|| {
        order.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &i| {
            let c = centers[i as usize];
            (lo.min(c), hi.max(c))
        })
    });
    let axis = longest(hi - lo);
    let pivot = (hi[axis] + lo[axis]) * 0.5;
    let mut left = 0;
    let mut right = order.len();
    while left < right {
        if centers[order[left] as usize][axis] >= pivot {
            left += 1
        } else {
            right -= 1;
            if centers[order[right] as usize][axis] >= pivot {
                order.swap(left, right);
                left += 1;
            }
        }
    }
    if left == 0 || left == order.len() {
        left = order.len() / 2
    }
    let children = leaves.len();
    leaves.extend([0..0, 0..0]);
    let (a, b) = order.split_at_mut(left);
    split(a, start, children, centers, None, leaves);
    split(b, start + left, children + 1, centers, None, leaves);
}

pub(super) fn organize(
    vertices: &mut Vec<[f32; 3]>,
    quads: &mut Vec<[u32; 4]>,
    edges: &mut [[u32; 2]],
) {
    let mut lo = Vec3::MAX;
    let mut hi = Vec3::MIN;
    let centers: Vec<_> = quads
        .iter()
        .map(|face| {
            let mut min = Vec3::MAX;
            let mut max = Vec3::MIN;
            for &v in face {
                let p = Vec3::from(vertices[v as usize]);
                min = min.min(p);
                max = max.max(p);
            }
            lo = lo.min(min);
            hi = hi.max(max);
            (min + max) * 0.5
        })
        .collect();
    let mut order: Vec<_> = (0..quads.len() as u32).collect();
    let mut leaves = Vec::from_iter(std::iter::once(0..0));
    split(&mut order, 0, 0, &centers, Some((lo, hi)), &mut leaves);
    let mut ids = vec![u32::MAX; vertices.len()];
    let mut new_points = Vec::with_capacity(vertices.len());
    let mut new_faces = Vec::with_capacity(quads.len());
    let mut group = Vec::new();
    for range in leaves {
        let faces = &order[range];
        group.clear();
        for &id in faces {
            group.extend(quads[id as usize]);
        }
        group.sort_unstable();
        for &index in &group {
            let entry = &mut ids[index as usize];
            if *entry == u32::MAX {
                *entry = new_points.len() as u32;
                new_points.push(vertices[index as usize]);
            }
        }
        new_faces.extend(
            faces
                .iter()
                .map(|&id| quads[id as usize].map(|i| ids[i as usize])),
        );
    }
    for edge in edges {
        *edge = edge.map(|i| ids[i as usize]);
    }
    *vertices = new_points;
    *quads = new_faces;
}
