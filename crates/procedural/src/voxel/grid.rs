//! Sparse index-space storage. A leaf is eight samples per side and only
//! leaves near triangles need storage. The nesting of 4096, 128 and 8-wide
//! regions determines the original cell traversal, even for negative axes.
use glam::{DVec3, IVec3};

pub(super) const LEAF: usize = 512;
pub(super) const AXES: [IVec3; 3] = [IVec3::X, IVec3::Y, IVec3::Z];

pub(super) struct Layout {
    start: IVec3,
    stride: IVec3,
    map: Vec<u32>,
    origins: Vec<IVec3>,
}

impl Layout {
    pub(super) fn new(points: &[DVec3], triangles: &[[u32; 3]]) -> Self {
        let mut lo = IVec3::MAX;
        let mut hi = IVec3::MIN;
        for v in points {
            let q = v.floor().as_ivec3();
            lo = lo.min(q);
            hi = hi.max(q);
        }
        let start = ((lo - IVec3::splat(2)) >> 3u32) - IVec3::ONE;
        let end = ((hi + IVec3::splat(2)) >> 3u32) + IVec3::ONE;
        let dims: IVec3 = end - start + IVec3::ONE;
        let stride = IVec3::new(dims.y * dims.z, dims.z, 1);
        let mut map = vec![u32::MAX; (dims.x * dims.y * dims.z) as usize];
        let mut origins = Vec::new();
        for &face in triangles {
            let [a, b, c] = face.map(|id| points[id as usize].floor().as_ivec3());
            let min: IVec3 = (a.min(b).min(c) - IVec3::splat(2)) >> 3u32;
            let max: IVec3 = (a.max(b).max(c) + IVec3::splat(2)) >> 3u32;
            for x in min.x..=max.x {
                for y in min.y..=max.y {
                    for z in min.z..=max.z {
                        let tile = IVec3::new(x, y, z);
                        let entry = &mut map[(tile - start).dot(stride) as usize];
                        if *entry == u32::MAX {
                            origins.push(tile * 8);
                            *entry = 0;
                        }
                    }
                }
            }
        }
        origins.sort_unstable_by_key(|&p| {
            [
                (p >> 12u32).to_array(),
                (p >> 7u32).to_array(),
                p.to_array(),
            ]
        });
        for (i, &origin) in origins.iter().enumerate() {
            map[((origin >> 3u32) - start).dot(stride) as usize] = (i * LEAF) as u32;
        }
        Self {
            start,
            stride,
            map,
            origins,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.origins.len() * LEAF
    }

    pub(super) fn locate(&self, p: IVec3) -> usize {
        let base = self.map[((p >> 3u32) - self.start).dot(self.stride) as usize];
        if base == u32::MAX {
            return usize::MAX;
        }
        base as usize + ((p.x & 7) * 64 + (p.y & 7) * 8 + (p.z & 7)) as usize
    }

    pub(super) fn position(&self, i: usize) -> IVec3 {
        self.origins[i / LEAF]
            + IVec3::new(
                ((i >> 6) & 7) as i32,
                ((i >> 3u32) & 7) as i32,
                (i & 7) as i32,
            )
    }

    // Between disjoint patches of the narrow band there can be entire
    // missing leaves. Link consecutive stored leaves in each column.
    pub(super) fn links(&self) -> Vec<[usize; 6]> {
        let mut links = vec![[usize::MAX; 6]; self.origins.len()];
        let mut previous = std::collections::HashMap::new();
        let mut indices: Vec<_> = (0..self.origins.len()).collect();
        indices.sort_unstable_by_key(|&i| self.origins[i].to_array());
        for axis in 0..3 {
            previous.clear();
            for &i in &indices {
                let mut key = self.origins[i];
                key[axis] = 0;
                if let Some(j) = previous.insert(key, i) {
                    links[i][2 * axis] = j * LEAF;
                    links[j][2 * axis + 1] = i * LEAF;
                }
            }
        }
        links
    }
}

pub(super) fn neighborhood() -> [IVec3; 27] {
    std::array::from_fn(|i| {
        let k = i as i32;
        IVec3::new(k / 9 - 1, k / 3 % 3 - 1, k % 3 - 1)
    })
}
