// A regular open quad tube has a bicubic Catmull-Clark limit. Evaluate the knots
// and half-knots without a precomputed stencil, including the smooth boundary rule.
use super::{SIDES as N, V, topology};
use std::array::from_fn;

fn basis(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        1. - 3. * t + 3. * t2 - t3,
        4. - 6. * t2 + 3. * t3,
        1. + 3. * t + 3. * t2 - 3. * t3,
        t3,
    ]
    .map(|w| w * (1. / 6.))
}
fn evaluate(cage: &[V], face: usize, u: f32, v: f32) -> V {
    let z = face / N;
    let j = face % N;
    let along = basis(u);
    let b = basis(v);
    let mut result = [0.; 3];
    for (row, weight) in b.into_iter().enumerate() {
        let mut a = along.map(|x| x * weight);
        // Apply the boundary rule after forming tensor weights to preserve
        // single-precision rounding along the two open rims.
        if z == 0 {
            a[1] += 2. * a[0];
            a[2] -= a[0];
            a[0] = 0.;
        }
        if z + 2 == cage.len() / N {
            a[2] += 2. * a[3];
            a[1] -= a[3];
            a[3] = 0.;
        }
        let pos = (j + N + 1 - row) % N;
        for (col, w) in a.into_iter().enumerate() {
            if w == 0. {
                continue;
            }
            let p = cage[(z + col - 1) * N + pos];
            for k in 0..3 {
                result[k] += p[k] * w;
            }
        }
    }
    result
}

// Keep knot, edge and face indices in separate contiguous ranges. Edges
// are assigned on first encounter, beginning with each quad's closing edge.
pub(super) fn append(cage: &[V], vertices: &mut Vec<V>, triangles: &mut Vec<[u32; 3]>) {
    let base = vertices.len();
    let n = cage.len();
    let fc = n - N;
    let centers = n + fc + n;
    let mut result = vec![[0.; 3]; centers + fc];
    triangles.reserve(fc * 8);
    let mut marked = vec![false; n];
    let mut edges = vec![usize::MAX; n + fc];
    let mut next = n;
    for i in 0..fc {
        let j = i / N * N + (i + N - 1) % N;
        let corners = [i, i + N, j + N, j];
        for (k, p) in corners.into_iter().enumerate() {
            if !marked[p] {
                result[p] = evaluate(
                    cage,
                    i,
                    if k == 1 || k == 2 { 1. } else { 0. },
                    if k > 1 { 1. } else { 0. },
                );
                marked[p] = true;
            }
        }
        let [da, ab, bc, cd] = from_fn(|idx| {
            let key = [i, n + i, i + N, n + j][idx];
            if edges[key] == usize::MAX {
                edges[key] = next;
                let (u, v) = [(0., 0.5), (0.5, 0.), (1., 0.5), (0.5, 1.)][idx];
                result[next] = evaluate(cage, i, u, v);
                next += 1;
            }
            edges[key]
        });
        let center = centers + i;
        result[center] = evaluate(cage, i, 0.5, 0.5);
        let [a, b, c, d] = corners;
        for ids in [
            [a, ab, center, da],
            [ab, b, bc, center],
            [center, bc, c, cd],
            [da, center, cd, d],
        ] {
            topology::quad(triangles, &result, ids, base);
        }
    }
    debug_assert_eq!(next, centers);
    vertices.extend(result);
}
