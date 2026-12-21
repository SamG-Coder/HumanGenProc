//! Reconstruct rigid surfaces one vertex at a time. The triangles identify
//! adjoining patches, so the stream carries no extra neighbour lists. The
//! remaining signed corrections are differences of **bit patterns**. They
//! preserve seams, asymmetric details, signed zeros and the exact source order.
//!
//! The stencil rules, edge table size and f32 evaluation order are part of
//! the wire format. Do not fuse the arithmetic or reorder the triangles.

type Vertex = [u8; 24];
type Point = [f32; 3];

// All dependencies are strictly earlier than the vertex they predict. ID
// 65535 can be a target on a full page, but never a dependency.
const NONE: u16 = u16::MAX;
const SLOTS: usize = 8192;

fn edge(a: u16, b: u16) -> usize {
    (usize::from(a) * 1003 + usize::from(b) * 337) & (SLOTS - 1)
}

fn position(rows: &[Vertex], id: u16) -> Point {
    let words = rows[id as usize].as_chunks::<4>().0;
    [words[0], words[1], words[2]].map(f32::from_le_bytes)
}

fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[derive(Clone, Copy)]
struct Stencil {
    a: u16,
    b: u16,
    opposite: u16,
}

impl Stencil {
    fn new(a: u16, b: u16, opposite: u16) -> Self {
        Self {
            a: a.min(b),
            b: a.max(b),
            opposite,
        }
    }

    fn predict(self, rows: &[Vertex], table: &[Self], id: u16) -> Point {
        let Self { a, b, opposite: d } = self;
        if a == NONE {
            return position(rows, id - 1);
        }
        let pa = position(rows, a);
        let pb = position(rows, b);
        if d == NONE {
            return add(pa, pb).map(|x| x * 0.5);
        }

        // Extend the two incident edges to complete the parallelogram.
        let pd = position(rows, d);
        let da = sub(pa, pd);
        let base = add(pb, da);
        let left = table[b as usize];
        let upper = table[a as usize];
        let along_row = (left.a == d) & (left.opposite != NONE);
        let along_column = (upper.b == d) & (upper.opposite != NONE);

        // Continue the changing section on lofted ribs and long bones.
        // When left.a == d, the left patch shares pd. When upper.b == d,
        // the upper patch shares the entire da edge. Reuse the same f32
        // subtractions, preserving the order of each mixed difference.
        if !along_row {
            if !along_column {
                return base;
            }
            let above = sub(position(rows, upper.a), position(rows, upper.opposite));
            return add(base, sub(da, above));
        }
        let left_edge = sub(pd, position(rows, left.opposite));
        let row_diff = sub(sub(pb, position(rows, left.b)), left_edge);
        if !along_column {
            return add(base, row_diff);
        }

        // Both adjacent patches match. If the diagonal also joins them,
        // it shares left_edge and the upper patch's opposite point.
        let upper_left = position(rows, upper.opposite);
        let col_diff = sub(da, sub(position(rows, upper.a), upper_left));
        let sum = add(row_diff, col_diff);
        let diagonal = table[d as usize];
        let adjustment = if (diagonal.opposite != NONE)
            & (diagonal.b == left.opposite)
            & (diagonal.a == upper.opposite)
        {
            let diagonal_diff = sub(
                left_edge,
                sub(upper_left, position(rows, diagonal.opposite)),
            );
            sub(sum, diagonal_diff)
        } else {
            sum.map(|x| x * 0.5)
        };
        add(base, adjustment)
    }
}

fn stencils(count: usize, faces: &[[u8; 6]]) -> Result<Vec<Stencil>, String> {
    let mut table = vec![Stencil::new(NONE, NONE, NONE); count];
    // Direct-mapped, with both endpoints checked after lookup. A collision
    // only discards a candidate. Work stays linear even at high valence.
    let mut edges = vec![[NONE; 3]; SLOTS];
    let mut prev = [NONE; 3];
    for &[al, ah, bl, bh, cl, ch] in faces {
        let [i, j, k] = [[al, ah], [bl, bh], [cl, ch]].map(u16::from_le_bytes);
        let c = i.max(j).max(k);
        if c as usize >= count {
            return Err("Invalid bone triangle index".into());
        }
        if (i == j) | (i == k) | (j == k) {
            prev = [NONE; 3];
            continue;
        }
        // Rotate without reversing the winding. The opposite side of (a,b)
        // must have been recorded as (b,a) and precede c in vertex order.
        let (a, b) = if k == c {
            (i, j)
        } else if i == c {
            (j, k)
        } else {
            (k, i)
        };
        // Read the old slot before any of the three writes can evict it.
        let [s, t, d] = edges[edge(b, a)];
        edges[edge(i, j)] = [i, j, k];
        edges[edge(j, k)] = [j, k, i];
        edges[edge(k, i)] = [k, i, j];
        let earlier = &mut table[a.max(b) as usize];
        if earlier.a == NONE {
            *earlier = Stencil::new(a.min(b), a.min(b), NONE);
        }

        // A pair (i,w,j), (i,j,k) supersedes the edge lookup for its
        // unique largest corner. Only w can be outside the current face.
        // If w wins, c still needs its ordinary triangle prediction.
        let quad = (prev[0] == i) & (prev[2] == j);
        let w = prev[1];
        if quad && w < c {
            table[c as usize] = if k == c {
                Stencil::new(i, j, w)
            } else {
                Stencil::new(k, w, i.min(j))
            };
        } else {
            if quad && w > c {
                table[w as usize] = Stencil::new(i, j, k);
            }
            let target = &mut table[c as usize];
            if target.opposite == NONE {
                if (d < c) & (s == b) & (t == a) {
                    *target = Stencil::new(a, b, d);
                } else if target.a == target.b {
                    *target = Stencil::new(a, b, NONE);
                }
            }
        }
        prev = [i, j, k];
    }
    Ok(table)
}

/// One unpadded page. The first point is literal. Traverse backwards when
/// encoding and forwards when decoding to read corrected neighbours in place.
/// Scratch is six bytes per vertex and a temporary 48 KiB edge cache.
pub(super) fn transform(vertices: &mut [u8], indices: &[u8], encode: bool) -> Result<(), String> {
    let (rows, tail) = vertices.as_chunks_mut::<24>();
    let (faces, extra) = indices.as_chunks::<6>();
    if !tail.is_empty()
        || !extra.is_empty()
        || faces.is_empty()
        || !(1..=65_536).contains(&rows.len())
    {
        return Err("Invalid bone page layout".into());
    }
    let table = stencils(rows.len(), faces)?;
    for step in 1..rows.len() {
        let i = if encode { rows.len() - step } else { step };
        let prediction = table[i].predict(rows, &table, i as u16);
        for (word, p) in rows[i].as_chunks_mut::<4>().0.iter_mut().zip(prediction) {
            let bits = u32::from_le_bytes(*word);
            let result = if encode {
                bits.wrapping_sub(p.to_bits())
            } else {
                bits.wrapping_add(p.to_bits())
            };
            *word = result.to_le_bytes();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records(points: &[Point]) -> Vec<u8> {
        let mut vertices = vec![0xa5; points.len() * 24];
        for (row, point) in vertices.as_chunks_mut::<24>().0.iter_mut().zip(points) {
            for (word, x) in row.as_chunks_mut::<4>().0.iter_mut().zip(point) {
                *word = x.to_le_bytes();
            }
        }
        vertices
    }

    fn triangles(ids: &[u16]) -> Vec<u8> {
        ids.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    #[test]
    fn loft_edges_and_diagonal_have_distinct_mixed_differences() {
        let points = [0., 3., 1., -1., 4., 3., 5., 2., 7.].map(|z| [0., 0., z]);
        let vertices = records(&points);
        let rows = vertices.as_chunks::<24>().0;
        let indices = triangles(&[
            0, 1, 4, 0, 4, 3, 1, 2, 5, 1, 5, 4, 3, 4, 7, 3, 7, 6, 4, 5, 8, 4, 8, 7,
        ]);
        let mut table = stencils(rows.len(), indices.as_chunks::<6>().0).unwrap();
        // The first two predictions use one adjacent patch each. The last
        // uses both mixed differences (-8 and 1) and their shared diagonal (2).
        for (id, expected) in [(5, 4.), (7, 12.), (8, -8.)] {
            assert_eq!(table[id].predict(rows, &table, id as u16)[2], expected);
        }
        // Without the shared diagonal the two differences are averaged.
        table[4].opposite = NONE;
        assert_eq!(table[8].predict(rows, &table, 8)[2], -2.5);
    }

    #[test]
    fn quad_overrides_only_the_unique_largest_corner() {
        let stencil = |[i, w, j, k]: [u16; 4], target: usize| {
            let bytes = triangles(&[i, w, j, i, j, k]);
            let table = stencils(4, bytes.as_chunks::<6>().0).unwrap();
            let Stencil { a, b, opposite } = table[target];
            [a, b, opposite]
        };
        // Rotate the largest corner through all four positions.
        for quad in [[3, 0, 2, 1], [0, 3, 1, 2], [2, 1, 3, 0], [1, 2, 0, 3]] {
            assert_eq!(stencil(quad, 3), [0, 1, 2]);
        }
        // The preceding triangle owns the largest ID, or both faces
        // have the same largest ID. Keep the ordinary midpoint for 2.
        assert_eq!(stencil([0, 3, 1, 2], 2), [0, 1, NONE]);
        assert_eq!(stencil([0, 2, 1, 2], 2), [0, 1, NONE]);
    }

    #[test]
    fn generated_loft_has_zero_interior_correction() {
        // Z changes along both directions. The ordinary parallelogram at
        // vertex 8 gives 3, but the mixed difference gives 4 exactly.
        let points: Vec<_> = (0..9)
            .map(|i| {
                let x = (i % 3) as f32;
                let y = (i / 3) as f32;
                [x, y, x * y]
            })
            .collect();
        let indices = triangles(&[
            0, 1, 4, 0, 4, 3, 1, 2, 5, 1, 5, 4, 3, 4, 7, 3, 7, 6, 4, 5, 8, 4, 8, 7,
        ]);
        let source = records(&points);
        let mut v = source.clone();
        transform(&mut v, &indices, true).unwrap();
        assert_eq!(&v[8 * 24..8 * 24 + 12], &[0; 12]);
        for row in v.chunks_exact(24) {
            assert_eq!(&row[12..], &[0xa5; 12]);
        }
        transform(&mut v, &indices, false).unwrap();
        assert_eq!(v, source);
    }

    #[test]
    fn directed_edge_and_sparse_fallbacks_preserve_bits() {
        let indices = triangles(&[0, 1, 2, 1, 0, 3, 4, 4, 4]);
        let source = records(&[
            [0.125, -0.0, 1.0],
            [0.25, 0.125, 1.0],
            [0.0, 0.0, 0.5],
            [0.375, 0.125, 1.5],
            [-0.0, 0.0, f32::from_bits(1)],
            [0.1, 0.2, -0.3],
        ]);
        let mut v = source.clone();
        transform(&mut v, &indices, true).unwrap();
        assert_eq!(&v[..24], &source[..24]);
        assert_eq!(&v[3 * 24..3 * 24 + 12], &[0; 12]);
        transform(&mut v, &indices, false).unwrap();
        assert_eq!(v, source);
    }

    #[test]
    fn last_vertex_of_a_full_page_is_a_valid_target() {
        let mut v = vec![0; 65_536 * 24];
        let last = 65_535 * 24;
        v[last..last + 4].copy_from_slice(&(-0.125_f32).to_le_bytes());
        let source = v.clone();
        let indices = triangles(&[65_535, 0, 2, 65_535, 2, 1, 65_535, 65_535, 65_535]);
        transform(&mut v, &indices, true).unwrap();
        transform(&mut v, &indices, false).unwrap();
        assert!(v == source);
        v.extend_from_slice(&[0; 24]);
        assert!(transform(&mut v, &indices, true).is_err());
    }

    #[test]
    fn malformed_page_is_rejected_before_writes() {
        let mut v = records(&[[1.0, 0.0, 0.5]; 3]);
        let source = v.clone();
        let bad = triangles(&[0, 1, 2, 1, 2, 3]);
        for mode in [false, true] {
            assert!(transform(&mut v, &[], mode).is_err());
            assert!(transform(&mut v, &bad[..5], mode).is_err());
            assert!(transform(&mut v[..71], &bad[..6], mode).is_err());
            assert!(transform(&mut [], &bad[..6], mode).is_err());
            assert!(transform(&mut v, &bad, mode).is_err());
            assert_eq!(v, source);
        }
    }
}
