//! Generate the six render triangles of a subdivided triangular face.
//! Preserve first-use vertex numbering, including alternate quad diagonals.
//! The same instructions also describe the control cage to the position solver.

use crate::{plane, read_u32, take};

const LIMIT: usize = 1 << 16;
const NEW: usize = usize::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Face {
    pub corners: [u16; 3],
    pub edges: [u16; 3],
    pub centre: u16,
    pub flips: u8,
}

impl Face {
    fn triangles(self) -> [u16; 18] {
        let mut out = [0; 18];
        for (k, quad) in out.as_chunks_mut::<6>().0.iter_mut().enumerate() {
            let [a, b, c, d] = [
                self.corners[k],
                self.edges[k],
                self.centre,
                self.edges[(k + 2) % 3],
            ];
            *quad = if self.flips & (1 << k) == 0 {
                [a, b, c, a, c, d]
            } else {
                [a, b, d, b, c, d]
            };
        }
        out
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn recognise(t: &[u16]) -> Option<Self> {
        if t.len() < 18
            || t[4] != t[10]
            || t[4] != t[16]
            || t[1] != t[11]
            || t[7] != t[17]
            || t[13] != t[5]
        {
            return None;
        }
        let mut flips = 0;
        for k in 0..3 {
            let q = &t[6 * k..];
            if q[0] == q[3] && q[2] == q[4] {
                continue;
            }
            if q[1] != q[3] || q[2] != q[5] {
                return None;
            }
            flips |= 1 << k;
        }
        Some(Self {
            corners: [t[0], t[6], t[12]],
            edges: [t[1], t[7], t[13]],
            centre: t[4],
            flips,
        })
    }
}

// A short adjacency list per lower endpoint, independent of platform hash
// order. An exceptionally high valence falls back to literal triangles at
// encode time. Bound each probe even for an untrusted instruction stream.
struct Edge {
    other: u16,
    midpoint: u16,
    previous: u32,
}
struct Topology {
    next: usize,
    heads: Vec<u32>,
    edges: Vec<Edge>,
}

impl Topology {
    fn new(count: usize) -> Self {
        Self {
            next: 0,
            heads: vec![u32::MAX; count],
            // Midpoints account for about half the vertices. Leave room
            // for cropped fans before growing the buffer at page seams.
            edges: Vec::with_capacity(count.div_ceil(2) + count / 64),
        }
    }

    fn edge(&self, a: usize, b: usize) -> usize {
        if a == NEW || b == NEW {
            return NEW;
        }
        let mut head = self.heads[a.min(b)];
        for _ in 0..16 {
            if head == u32::MAX {
                break;
            }
            let node = &self.edges[head as usize];
            if node.other as usize == a.max(b) {
                return node.midpoint as usize;
            }
            head = node.previous;
        }
        NEW
    }

    fn face(&self, codes: [u16; 3], flips: u8) -> Option<(Face, usize)> {
        let mut corners = [NEW; 3];
        for (v, code) in corners.iter_mut().zip(codes) {
            if code != 0 {
                *v = self.next.checked_sub(code as usize)?;
            }
        }
        let mut edges: [usize; 3] =
            std::array::from_fn(|k| self.edge(corners[k], corners[(k + 1) % 3]));
        let mut next = self.next;
        let mut assign = |v: &mut usize| {
            if *v == NEW {
                *v = next;
                next += 1;
            }
        };
        let mut centre = NEW;
        assign(&mut corners[0]);
        assign(&mut edges[0]);
        if flips & 1 != 0 {
            assign(&mut edges[2]);
        }
        assign(&mut centre);
        assign(&mut edges[2]);
        assign(&mut corners[1]);
        assign(&mut edges[1]);
        assign(&mut corners[2]);
        if next > self.heads.len() {
            return None;
        }
        Some((
            Face {
                corners: corners.map(|v| v as u16),
                edges: edges.map(|v| v as u16),
                centre: centre as u16,
                flips,
            },
            next,
        ))
    }

    // At page cuts a midpoint can already exist, introduced by a
    // preceding literal triangle. Such a face still has its original
    // control cage. Accept explicit IDs after checking their creation order.
    fn boundary(&self, face: Face) -> Option<usize> {
        let mut next = self.next;
        for id in face.triangles() {
            let id = id as usize;
            if id > next || id >= self.heads.len() {
                return None;
            }
            next += usize::from(id == next);
        }
        Some(next)
    }

    fn commit(&mut self, face: Face, next: usize) {
        for i in 0..3 {
            let a = face.corners[i];
            let b = face.corners[(i + 1) % 3];
            if (face.edges[i] as usize) < self.next
                && self.edge(a as usize, b as usize) == face.edges[i] as usize
            {
                continue;
            }
            let head = &mut self.heads[a.min(b) as usize];
            self.edges.push(Edge {
                other: a.max(b),
                midpoint: face.edges[i],
                previous: *head,
            });
            *head = (self.edges.len() - 1) as u32;
        }
        self.next = next;
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn encode(indices: &[u8], available: &[bool]) -> Option<(Vec<u8>, Vec<Face>)> {
    use crate::encoder::write_plane;
    let words: Vec<_> = indices
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&v| u16::from_le_bytes(v))
        .collect();
    let mut source = words.as_slice();
    let mut topology = Topology::new(available.len());
    let mut ops = Vec::new();
    let mut low = Vec::new();
    let mut high = Vec::new();
    let mut faces = Vec::new();
    let mut boundary = Vec::new();
    while !source.is_empty() {
        // Use only faces whose three controls exist in the source cage.
        let patch = Face::recognise(source).filter(|face| {
            face.corners
                .iter()
                .all(|&i| available.get(i as usize) == Some(&true))
        });
        let code = if let Some(face) = patch {
            let predicted = face
                .corners
                .map(|v| topology.next.saturating_sub(v as usize) as u16);
            let (code, next) = if let Some((generated, next)) = topology.face(predicted, face.flips)
                && generated == face
            {
                ops.push(8 | face.flips);
                (predicted, next)
            } else {
                let next = topology.boundary(face)?;
                ops.push(16 | face.flips);
                for id in face.edges.into_iter().chain([face.centre]) {
                    boundary.extend_from_slice(&id.to_le_bytes());
                }
                (face.corners, next)
            };
            topology.commit(face, next);
            faces.push(face);
            source = &source[18..];
            code
        } else {
            let mut code = [0; 3];
            for (lane, &v) in code.iter_mut().zip(&source[..3]) {
                // Once the domain is full, distance 65536 wraps to zero
                // and refers to vertex zero instead of allocating a new ID.
                *lane = topology.next.checked_sub(v as usize)? as u16;
                topology.next += usize::from(topology.next == v as usize);
            }
            if topology.next > available.len() {
                return None;
            }
            ops.push(0);
            source = &source[3..];
            code
        };
        for id in code {
            let [lo, hi] = id.to_le_bytes();
            low.push(lo);
            high.push(hi);
        }
    }
    if faces.is_empty() || topology.next != available.len() {
        return None;
    }
    let mut out = (ops.len() as u32).to_le_bytes().to_vec();
    for lane in [&ops, &low, &high] {
        write_plane(lane, &mut out);
    }
    out.extend_from_slice(&boundary);
    Some((out, faces))
}

pub(super) fn decode(
    src: &mut &[u8],
    indices: &mut [u8],
    count: usize,
) -> Result<Vec<Face>, String> {
    let n = read_u32(src)? as usize;
    if !(1..=LIMIT).contains(&count)
        || !(1..=indices.len() / 6).contains(&n)
        || n * 36 < indices.len()
    {
        return Err("Invalid subdivision program dimensions".into());
    }
    // One instruction byte and three little-endian corner IDs per operation.
    let mut lanes = vec![0; n * 7];
    let (op, ids) = lanes.split_at_mut(n);
    let (lo, hi) = ids.split_at_mut(n * 3);
    plane(src, op)?;
    plane(src, lo)?;
    plane(src, hi)?;
    let mut state = Topology::new(count);
    let mut faces = Vec::with_capacity(indices.len() / 36);
    let mut rest = indices;
    for (i, &tag) in op.iter().enumerate() {
        let code: [u16; 3] =
            std::array::from_fn(|k| u16::from_le_bytes([lo[i * 3 + k], hi[i * 3 + k]]));
        let (dest, tail) = rest
            .split_at_mut_checked(if tag == 0 { 6 } else { 36 })
            .ok_or("Too many generated faces")?;
        rest = tail;
        let words = dest.as_chunks_mut::<2>().0;
        match tag {
            0 => {
                for (dst, v) in words.iter_mut().zip(code) {
                    let id = if v == 0 && state.next == LIMIT {
                        0
                    } else {
                        state
                            .next
                            .checked_sub(v as usize)
                            .ok_or("Invalid local triangle")?
                    };
                    if id >= count {
                        return Err("Triangle outside page".into());
                    }
                    *dst = (id as u16).to_le_bytes();
                    state.next += usize::from(id == state.next);
                }
            }
            8..=23 => {
                let (face, next) = if tag < 16 {
                    state
                        .face(code, tag & 7)
                        .ok_or("Invalid subdivision control index")?
                } else {
                    let ids = take(src, 8)?.as_chunks::<2>().0;
                    let face = Face {
                        corners: code,
                        edges: std::array::from_fn(|i| u16::from_le_bytes(ids[i])),
                        centre: u16::from_le_bytes(ids[3]),
                        flips: tag & 7,
                    };
                    let next = state.boundary(face).ok_or("Invalid subdivision boundary")?;
                    (face, next)
                };
                state.commit(face, next);
                faces.push(face);
                for (dst, id) in words.iter_mut().zip(face.triangles()) {
                    *dst = id.to_le_bytes();
                }
            }
            _ => return Err("Unknown subdivision instruction".into()),
        }
    }
    if !rest.is_empty() || state.next != count || faces.is_empty() {
        return Err("Incomplete generated page".into());
    }
    Ok(faces)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn shared_edge_diagonals_and_page_cut_preserve_first_use_order() {
        for flips in 0..8 {
            let (centre, last) = if flips & 1 == 0 { (2, 3) } else { (3, 2) };
            let a = Face {
                corners: [0, 4, 6],
                edges: [1, 5, last],
                centre,
                flips,
            };
            let b = Face {
                corners: [4, 0, 10],
                edges: [1, 9, 8],
                centre: 7,
                flips: 0,
            };
            for cut in [false, true] {
                let mut original = Vec::new();
                if cut {
                    original.extend_from_slice(&a.triangles()[..3]);
                }
                original.extend(a.triangles());
                original.extend(b.triangles());
                original.extend([4, 1, 0]);
                let bytes: Vec<_> = original.into_iter().flat_map(u16::to_le_bytes).collect();
                let (encoded, faces) = encode(&bytes, &[true; 11]).unwrap();
                assert_eq!(faces, [a, b]);
                let mut actual = vec![0; bytes.len()];
                let mut src = encoded.as_slice();
                assert_eq!(decode(&mut src, &mut actual, 11).unwrap(), faces);
                assert!(src.is_empty());
                assert_eq!(actual, bytes);
                assert!(decode(&mut encoded.as_slice(), &mut actual, 10).is_err());
                for len in 0..encoded.len() {
                    assert!(decode(&mut &encoded[..len], &mut actual, 11).is_err());
                }
            }
        }
    }

    #[test]
    fn plain_triangle_can_reference_zero_after_allocating_65536_ids() {
        let mut t = Topology::new(LIMIT);
        t.next = LIMIT;
        assert!(t.face([0, 1, 2], 0).is_none());
        // Vertex zero now has a wrapping distance of zero. The page
        // contains one generated face followed by literal triangles.
        let f = Face {
            corners: [0, 4, 6],
            edges: [1, 5, 3],
            centre: 2,
            flips: 0,
        };
        let bytes: Vec<_> = f
            .triangles()
            .into_iter()
            .chain(7..=u16::MAX)
            .chain([0, 1, u16::MAX])
            .flat_map(u16::to_le_bytes)
            .collect();
        let (encoded, _) = encode(&bytes, &vec![true; LIMIT]).unwrap();
        let mut actual = vec![0; bytes.len()];
        decode(&mut encoded.as_slice(), &mut actual, LIMIT).unwrap();
        assert_eq!(actual, bytes);
    }
}
