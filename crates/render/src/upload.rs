//! Send contiguous changed strand ranges only. Ribbon topology remains fixed.
use crate::mesh;
use human_model::Patch;
use std::ops::Range;

const BYTES_PER_POINT: usize = 2 * size_of::<mesh::Vertex>();
const MAX_WRITES: usize = 32;
const MERGE_GAP_BYTES: usize = 1024;

struct Span {
    strands: Range<usize>,
    bytes: Range<usize>,
}

/// The only writable geometry binding is the hair vertex buffer. Validate
/// all edits before the first write so that a failed patch leaves no residue.
pub fn update(
    current: &mut Patch,
    next: &Patch,
    mut write: impl FnMut(u64, &[u8]),
) -> Result<u64, String> {
    if current.vertices != next.vertices || current.triangles != next.triangles {
        return Err("Change of skin requires a new viewport".into());
    }
    if current.strands.len() != next.strands.len() {
        return Err("Change of anchors requires a new viewport".into());
    }
    let mut spans: Vec<Span> = Vec::new();
    let mut offset = 0;
    for (i, (a, b)) in current.strands.iter().zip(&next.strands).enumerate() {
        if a.id != b.id
            || a.weights != b.weights
            || a.triangle != b.triangle
            || a.points.len() != b.points.len()
        {
            return Err("Change of anchors requires a new viewport".into());
        }
        let start = offset;
        offset += a.points.len() * BYTES_PER_POINT;
        if spans.len() > MAX_WRITES || a.points == b.points {
            continue;
        }
        if let Some(last) = spans.last_mut()
            && start - last.bytes.end <= MERGE_GAP_BYTES
        {
            last.strands.end = i + 1;
            last.bytes.end = offset;
        } else {
            spans.push(Span {
                strands: i..i + 1,
                bytes: start..offset,
            });
        }
    }
    if spans.is_empty() {
        return Ok(0);
    }
    next.validate()?;
    // Widely scattered or near-total changes cost less in one batch.
    let mut total = spans.iter().map(|s| s.bytes.len()).sum::<usize>();
    if spans.len() > MAX_WRITES || total * 4 >= offset * 3 {
        spans.clear();
        spans.push(Span {
            strands: 0..next.strands.len(),
            bytes: 0..offset,
        });
        total = offset;
    }
    for span in spans {
        let strands = &next.strands[span.strands.clone()];
        let data = mesh::ribbon_slice(strands);
        debug_assert_eq!(size_of_val(data.as_slice()), span.bytes.len());
        write(span.bytes.start as u64, bytemuck::cast_slice(&data));
        current.strands[span.strands].clone_from_slice(strands);
    }
    Ok(total as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_and_bulk_uploads_match_full_rebuild() {
        for (indices, expected_calls) in [
            (vec![13], 1),
            (vec![12, 13, 15, 130], 2),
            ((0..1000).step_by(10).collect(), 1),
            ((0..2400).collect(), 1),
        ] {
            let mut patch = Patch::synthetic();
            let mut next = patch.clone();
            let mut gpu = mesh::ribbons(&patch);
            for &i in &indices {
                next.strands[i].points[3][1] += 0.0001;
            }
            let mut calls = 0;
            let count = update(&mut patch, &next, |offset, data| {
                let start = offset as usize;
                bytemuck::cast_slice_mut(&mut gpu)[start..start + data.len()].copy_from_slice(data);
                calls += 1;
            })
            .unwrap();
            assert_eq!(calls, expected_calls);
            if indices.len() == 1 {
                assert_eq!(
                    count as usize,
                    patch.strands[13].points.len() * BYTES_PER_POINT
                );
                assert!((count as usize) < size_of_val(gpu.as_slice()));
            }
            assert_eq!(gpu, mesh::ribbons(&next));
            assert_eq!(patch, next);
            assert_eq!(
                update(&mut patch, &next, |_, _| panic!("unchanged patch uploaded")).unwrap(),
                0
            );
        }
    }

    #[test]
    fn invalid_update_never_uploads() {
        let mut patch = Patch::synthetic();
        let mut next = patch.clone();
        next.strands[0].points[1][0] += 0.0001;
        next.strands.last_mut().unwrap().points[0][0] += 0.1;
        assert!(update(&mut patch, &next, |_, _| panic!("partial upload")).is_err());
        next.vertices[0][0] += 0.001;
        assert!(update(&mut patch, &next, |_, _| panic!("skin upload")).is_err());
    }
}
