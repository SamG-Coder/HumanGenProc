//! Keep bones rigid even when a draw page crosses a joint, or a bone
//! spans multiple pages. The small range table comes from the same pinned
//! mesh inventory as the bake. No additional geometry or vertex buffers.
use super::{BONES, Page, Walk, gpu};

const RIGID: u32 = 1 << 30;

#[derive(Default)]
pub(super) struct Segments([Vec<(u32, u32)>; 25]);

impl Segments {
    pub(super) fn decode(words: &mut impl Iterator<Item = u32>) -> Result<Self, String> {
        let mut out = Self::default();
        let mut used = [false; BONES];
        for _ in 0..BONES {
            let layer = words.next().ok_or("Missing rigid layer")?;
            let id = words.next().ok_or("Missing bone ID")?;
            let end = words.next().ok_or("Missing bone boundary")?;
            let entries = out.0.get_mut(layer as usize).ok_or("Invalid bone layer")?;
            if id >= BONES as u32
                || std::mem::replace(&mut used[id as usize], true)
                || !end.is_multiple_of(3)
                || end <= entries.last().map_or(0, |s| s.0)
            {
                return Err("Invalid bone interval".into());
            }
            entries.push((end, id));
        }
        Ok(out)
    }

    fn visit(
        &self,
        layer: usize,
        first: u32,
        count: u32,
        mut draw: impl FnMut(std::ops::Range<u32>, u32),
    ) -> bool {
        let Some(entries) = self.0.get(layer) else {
            return false;
        };
        let limit = first + count;
        if entries.last().is_none_or(|e| e.0 < limit) {
            return false;
        }
        let mut start = first;
        for &(end, id) in &entries[entries.partition_point(|e| e.0 <= first)..] {
            draw(start - first..end.min(limit) - first, id);
            if end >= limit {
                break;
            }
            start = end;
        }
        true
    }
}

impl Walk {
    pub(crate) fn draw_bone_page(&self, pass: &mut gpu::RenderPass<'_>, page: &Page) -> bool {
        let (Some(slice), Some(clip)) = (&page.baked, &self.clip) else {
            return false;
        };
        clip.rigid.visit(
            page.bit.trailing_zeros() as usize,
            slice.first_index,
            page.count,
            |range, bone| {
                let id = RIGID | bone;
                pass.draw_indexed(range, 0, id..id + 1);
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_triangle_has_one_owner_across_cuts_and_culled_pages() {
        let mut bones = Segments::default();
        bones.0[23] = vec![(12, 3), (27, 4), (30, 11)];
        let mut calls = Vec::new();
        assert!(bones.visit(23, 9, 21, |r, b| calls.push((r, b))));
        assert_eq!(calls, [(0..3, 3), (3..18, 4), (18..21, 11)]);
        calls.clear();
        assert!(bones.visit(23, 12, 9, |r, b| calls.push((r, b))));
        assert_eq!(calls, [(0..9, 4)]);
        assert!(!bones.visit(19, 0, 12, |_, _| panic!()));
    }
}
