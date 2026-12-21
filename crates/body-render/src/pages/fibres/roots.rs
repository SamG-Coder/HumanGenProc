//! Walk bindings follow emitted guide points. Both ribbon sides use the
//! original Blender attachment triangle and its barycentric coordinates.
use std::sync::Arc;

const ID_BITS: u32 = 18;
const FULL_WEIGHT: f32 = ((1 << (32 - ID_BITS)) - 1) as f32;

#[derive(Default)]
pub(super) struct Roots {
    guides: Vec<([u32; 3], usize)>,
}

impl Roots {
    pub(super) fn push(
        &mut self,
        anchors: [u32; 3],
        weights: [f32; 3],
        points: usize,
    ) -> Result<(), &'static str> {
        // Match the original T09 index domain and barycentric tolerance.
        // Eleven abdomen roots refer to the first eight fitting points.
        if !(2..=super::MAX_POINTS).contains(&points)
            || anchors
                .iter()
                .any(|&id| id >= 134_709 || (id < 8) != (anchors[0] < 8))
            || !weights.iter().all(|w| (-1e-5..=1.00001).contains(w))
            || (weights.iter().sum::<f32>() - 1.).abs() > 1e-5
        {
            return Err("Invalid T09 guide attachment");
        }
        let corners = std::array::from_fn(|i| {
            let weight = (weights[i].clamp(0., 1.) * FULL_WEIGHT).round() as u32;
            anchors[i] | (weight << ID_BITS)
        });
        self.guides.push((corners, points));
        Ok(())
    }

    /// A uniform page stores its point stride followed by three words
    /// per guide. A mixed trim uses stride zero and inserts two words per
    /// 32 points so the shader can locate any guide in constant time.
    pub(super) fn take(&mut self) -> Arc<[u32]> {
        let first = self.guides[0].1;
        let uniform = self.guides.iter().all(|&(_, n)| n == first);
        let blocks = if uniform {
            0
        } else {
            self.guides
                .iter()
                .map(|&(_, n)| n)
                .sum::<usize>()
                .div_ceil(32)
        };
        let mut page = Vec::with_capacity(1 + 2 * blocks + 3 * self.guides.len());
        if uniform {
            page.push(first as u32);
        } else {
            page.resize(1 + 2 * blocks, 0);
            let mut point = 0;
            for &(_, n) in &self.guides {
                page[2 + 2 * (point / 32)] |= 1 << (point % 32);
                point += n;
            }
            // Add three words for every start bit up to and including the
            // queried point. At point zero the first bit is always set.
            let mut base = page.len() as u32 - 3;
            for pair in page[1..].chunks_exact_mut(2) {
                pair[0] = base;
                base += 3 * pair[1].count_ones();
            }
        }
        for (corners, _) in self.guides.drain(..) {
            page.extend(corners);
        }
        page.into()
    }
}

#[cfg(test)]
pub(super) fn decode(page: &[u32], point: usize) -> ([u32; 3], [f32; 3]) {
    let i = if page[0] == 0 {
        let j = 1 + 2 * (point / 32);
        let mask = u32::MAX >> (31 - point % 32);
        (page[j] + 3 * (page[j + 1] & mask).count_ones()) as usize
    } else {
        1 + 3 * (point / page[0] as usize)
    };
    let ids = std::array::from_fn(|k| page[i + k] & ((1 << ID_BITS) - 1));
    let weights = std::array::from_fn(|k| (page[i + k] >> ID_BITS) as f32 / FULL_WEIGHT);
    (ids, weights)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_source_corners_and_reset_after_each_page() {
        let mut roots = Roots::default();
        roots.push([134_708, 11, 37], [0.1, 0.7, 0.2], 7).unwrap();
        roots.push([11, 37, 45], [0.3, 0.1, 0.6], 7).unwrap();
        let first = roots.take();
        roots.push([7, 6, 4], [0.5, 0.5, 0.], 2).unwrap();
        let second = roots.take();
        assert_eq!(decode(&second, 1).0, [7, 6, 4]);
        assert_eq!((first.len(), first[0]), (7, 7));
        let (ids, w) = decode(&first, 6);
        assert_eq!(ids, [134_708, 11, 37]);
        for (actual, source) in w.into_iter().zip([0.1, 0.7, 0.2]) {
            assert!((actual - source).abs() < 0.000031);
        }
        assert_eq!(decode(&first, 7).0, [11, 37, 45]);
    }

    #[test]
    fn block_lookup_handles_boundary_starts_and_spanning_guides() {
        let mut roots = Roots::default();
        let mut expected = Vec::new();
        for (i, len) in [31, 2, 31, 32, 32, 5, 32, 32].into_iter().enumerate() {
            let ids = [100 + i as u32, 9, 10];
            roots.push(ids, [1., 0., 0.], len).unwrap();
            expected.extend(std::iter::repeat_n(ids, len));
        }
        let table = roots.take();
        assert_eq!(table[0], 0);
        assert_eq!(table.len(), 1 + 2 * expected.len().div_ceil(32) + 3 * 8);
        for (point, ids) in expected.into_iter().enumerate() {
            assert_eq!(decode(&table, point), (ids, [1., 0., 0.]));
        }
    }

    #[test]
    fn reject_bad_anchor_or_weight_before_publication() {
        let mut roots = Roots::default();
        assert!(roots.push([8, 9, 134_709], [1., 0., 0.], 7).is_err());
        assert!(roots.push([7, 9, 10], [1., 0., 0.], 7).is_err());
        for w in [[f32::NAN, 0., 0.], [1., 1., 0.], [0.8, -0.1, 0.3]] {
            assert!(roots.push([8, 9, 10], w, 7).is_err());
        }
        assert!(roots.guides.is_empty());
    }
}
