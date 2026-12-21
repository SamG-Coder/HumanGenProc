//! Each evaluated Blender point carries two sides of a camera-facing ribbon.
//! Preserve the guide centre, radius and ordering through camera changes.
mod roots;

use super::{Batch, HAIR, Page, gpu};
use glam::Vec3;
use gpu::util::DeviceExt;
use human_assembly::Hair;
use std::collections::BTreeMap;

const MAX_RADIUS_M: f32 = 0.00025;
pub(super) const CHUNK_GUIDES: usize = 4096;

fn pigment(name: &str) -> Result<f32, String> {
    human_procedural::hair::melanin(name)
        .or_else(|| human_procedural::brows::melanin(name))
        .filter(|x| (0.0..=1.0).contains(x))
        .ok_or_else(|| format!("Missing hair pigment for {name}"))
}

const fn unorm(x: f32) -> u8 {
    (255. * x.clamp(0., 1.)).round() as u8
}

// Study groom.py uses MELANIN mode, redness .24, pigment jitter .21,
// roughness .37 with .22 jitter and radial roughness .48. Use a stable
// per-guide sample because Cycles' internal random attribute isn't exported.
// Invert the Principled Hair absorption fit for an RGB albedo approximation.
// Source parameters: Cycles kernel/closure/bsdf_util.h and svm/closure.h.
fn material(melanin: f32, sample: f32) -> (u32, u8) {
    let concentration = -(1. - melanin * (1. + sample * 0.21)).max(1e-4).ln();
    let variation = 1. + 0.22 * sample;
    let r = 0.48 * variation;
    let scale = 5.969 - 0.215 * r + 2.532 * r * r - 10.73 * r.powi(3)
        + 5.574 * r.powi(4)
        + 0.245 * r.powi(5);
    let extinction = Vec3::new(0.506, 0.841, 1.653).lerp(Vec3::new(0.343, 0.733, 1.924), 0.24);
    let [red, green, blue] = extinction
        .to_array()
        .map(|a| unorm((-scale * (a * concentration).sqrt()).exp()));
    (
        u32::from_ne_bytes([red, green, blue, 7]),
        unorm(0.37 * variation),
    )
}

// Use both the signed tangent's fourth channel and the spare UNORM byte.
// Reserve a nonzero side even when the source tapers to zero at the tip.
fn pack_radius(radius: f32) -> (i8, u8) {
    let r = 126. * (radius / MAX_RADIUS_M);
    // The input check limits r to [0, 126], where truncation equals floor.
    let coarse = r as i8;
    (1 + coarse, unorm(r - f32::from(coarse)))
}

// Keep the exact UNORM progression for every emitted guide length, including cuts.
const MAX_POINTS: usize = 32;
const PROGRESS: [[u8; MAX_POINTS]; MAX_POINTS + 1] = {
    let mut table = [[0; MAX_POINTS]; MAX_POINTS + 1];
    let mut n = 2;
    while n <= MAX_POINTS {
        let mut i = 0;
        while i < n {
            table[n][i] = unorm(i as f32 / (n - 1) as f32);
            i += 1;
        }
        n += 1;
    }
    table
};

#[inline]
pub(super) fn strand(
    batch: &mut Batch,
    points: &[[f32; 3]],
    radii: &[f32],
    shade: f32,
    seed: u32,
    emit_indices: bool,
) -> usize {
    // Trimmed guides keep their original storage and root attachment.
    // Drop only the coincident tail emitted by the cutter.
    let mut end = points.len();
    while end > 1 && points[end - 1] == points[end - 2] {
        end -= 1;
    }
    if end < 2 {
        return 0;
    }
    let points = &points[..end];
    let sample = (seed.wrapping_mul(0x9e3779b9) >> 8) as f32 / 8_388_608. - 1.;
    let (colour, roughness) = material(shade, sample);
    let last = points.len() - 1;
    let progress = &PROGRESS[points.len()];
    for (i, &[x, y, z]) in points.iter().enumerate() {
        let tangent =
            Vec3::from(points[(i + 1).min(last)]) - Vec3::from(points[i.saturating_sub(1)]);
        let [a, b, c] = tangent
            .try_normalize()
            .unwrap_or(Vec3::Y)
            .to_array()
            .map(|v| (v * 127.).round() as i8 as u8);
        let (radius, fine) = pack_radius(radii[i]);
        let params = u32::from_ne_bytes([roughness, 255, progress[i], fine]);
        let k = batch.vertices.len() as u32;
        batch.vertices.extend([-radius, radius].map(|side| {
            [
                x.to_bits(),
                y.to_bits(),
                z.to_bits(),
                u32::from_ne_bytes([a, b, c, side as u8]),
                colour,
                params,
            ]
        }));
        if emit_indices && i > 0 {
            batch.indices.extend([k - 2, k - 1, k, k, k - 1, k + 1]);
        }
    }
    end
}

pub(super) fn upload(
    device: &gpu::Device,
    hair: &[Hair],
    pages: &mut Vec<Page>,
    batch: &mut Batch,
    jaw: &super::detail::Weights,
) -> Result<(), String> {
    build(device, hair, pages, batch, &[], &[], jaw)
}

fn build(
    device: &gpu::Device,
    hair: &[Hair],
    pages: &mut Vec<Page>,
    batch: &mut Batch,
    resident: &[Page],
    dirty: &[&str],
    jaw: &super::detail::Weights,
) -> Result<(), String> {
    // Complete, uncut chunks with the same point count have identical local
    // triangles even across regions. Keep the cache local to this device upload.
    let mut ribbons = BTreeMap::<usize, Page>::new();
    let mut roots = roots::Roots::default();
    // The pass visits pages backwards but primitives within a page forwards.
    // Keep independent draws for each source chunk, then reverse their storage
    // within each original 32 MiB batch to reproduce the same blending order.
    let mut first = pages.len();
    let mut used = 0;
    for (region, h) in hair.iter().enumerate() {
        let rebuild = resident.is_empty() || dirty.contains(&h.name.as_str());
        if !(2..=MAX_POINTS).contains(&h.points)
            || h.radii.len() != h.positions.len()
            || !h.positions.len().is_multiple_of(h.points)
            || (rebuild && h.radii.iter().any(|r| !(0.0..=MAX_RADIUS_M).contains(r)))
        {
            return Err(format!("Unexpected curve geometry for {}", h.name));
        }
        let shade = pigment(&h.name)?;
        let seed = h
            .name
            .bytes()
            .fold(0u32, |s, c| s.wrapping_mul(31).wrapping_add(c.into()));
        let count = h.positions.len() / h.points;
        // Disabled beard banks keep their source anchors for reactivation.
        if rebuild && count != 0 && (h.anchors.len() != count || h.weights.len() != count) {
            return Err(format!("Missing guide attachments for {}", h.name));
        }
        for start in (0..count).step_by(CHUNK_GUIDES) {
            let end = (start + CHUNK_GUIDES).min(count);
            // Original append reserves full guides but only charges emitted bytes.
            let worst = (end - start)
                * (2 * h.points * size_of::<[u32; 6]>() + 6 * (h.points - 1) * size_of::<u32>());
            if used + worst > super::LIMIT {
                pages[first..].reverse();
                first = pages.len();
                used = 0;
            }
            let key = Some((region, start));
            let before = pages.len();
            if rebuild {
                // One shortened tail shifts all following local vertex indices.
                let complete = end - start == CHUNK_GUIDES
                    && h.positions[start * h.points..end * h.points]
                        .chunks_exact(h.points)
                        .all(|g| g[h.points - 1] != g[h.points - 2]);
                let template = if complete {
                    batch.vertices.reserve(2 * CHUNK_GUIDES * h.points);
                    ribbons.get(&h.points)
                } else {
                    None
                };
                for i in start..end {
                    let range = i * h.points..(i + 1) * h.points;
                    let first_vertex = batch.vertices.len();
                    let points = strand(
                        batch,
                        &h.positions[range.clone()],
                        &h.radii[range],
                        shade,
                        seed.wrapping_add(i as u32),
                        template.is_none(),
                    );
                    if points != 0 {
                        roots.push(h.anchors[i], h.weights[i], points)?;
                        if jaw.enabled()
                            && matches!(
                                h.name.as_str(),
                                "Jaw and chin" | "Upper lip" | "Cheeks" | "Fine facial hair"
                            )
                        {
                            let weight =
                                jaw.guide(h.anchors[i], h.weights[i], h.positions[i * h.points]);
                            for v in &mut batch.vertices[first_vertex..] {
                                let mut p = v[5].to_ne_bytes();
                                p[1] = weight;
                                v[5] = u32::from_ne_bytes(p);
                            }
                        }
                    }
                }
                if let Some(page) = template {
                    let vertex = device.create_buffer_init(&gpu::util::BufferInitDescriptor {
                        label: Some("Ribbon vertices"),
                        usage: super::page_usage(gpu::BufferUsages::VERTEX),
                        contents: bytemuck::cast_slice(&batch.vertices),
                    });
                    pages.push(Page {
                        vertex,
                        ..page.clone()
                    });
                    batch.vertices.clear();
                } else {
                    batch.flush(device, pages, HAIR);
                    if complete {
                        ribbons.insert(h.points, pages[before].clone());
                    }
                }
                // Shared index buffers do not imply shared skin attachments.
                if let Some(page) = pages.get_mut(before) {
                    page.walk_roots = Some(roots.take());
                }
            } else if let Some(page) = resident.iter().find(|p| p.fibre == key) {
                // wgpu handles share the original allocations. Fully clipped chunks
                // have no page, even if the source still has all its guide slots.
                pages.push(page.clone());
            }
            if let Some(page) = pages.get_mut(before) {
                page.fibre = key;
                page.head_visible = h.positions[start * h.points..end * h.points]
                    .iter()
                    .any(|p| p[1] >= super::HEAD_MIN);
                // Keep the original logical u32 page breaks. Counting the new
                // u16 buffer size here would reorder blended primitives.
                used += page.vertex.size() as usize + page.count as usize * size_of::<u32>();
            }
        }
    }
    pages[first..].reverse();
    Ok(())
}

impl crate::Renderer {
    /// Rebuild all fibre buffers, retaining anatomy, camera and privacy pages.
    pub fn replace_groom(&mut self, hair: &[Hair]) -> Result<(), String> {
        let names: Vec<_> = hair.iter().map(|h| h.name.as_str()).collect();
        self.replace_groom_regions(hair, &names)
    }

    /// Supply the complete groom in the original region order. Include every
    /// modified region in dirty, including banks becoming dormant or active.
    pub fn replace_groom_regions(&mut self, hair: &[Hair], dirty: &[&str]) -> Result<(), String> {
        self.require_ready()?;
        let mut changed = Vec::new();
        build(
            &self.device,
            hair,
            &mut changed,
            &mut Batch::default(),
            &self.pages,
            dirty,
            &self.display.jaw,
        )?;
        self.pages.retain(|page| page.bit != HAIR);
        let guard = self
            .pages
            .iter()
            .position(|page| page.bit == 0)
            .unwrap_or(self.pages.len());
        self.pages.splice(guard..guard, changed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires private assembly, beard banks and GPU"]
    fn selective_upload_matches_full_render_and_restores_dormant_banks() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let mut body = human_assembly::load_reader(
            &std::fs::read_to_string(root.join("assembly/manifest.json")).unwrap(),
            std::fs::File::open(root.join("assembly/data.bin")).unwrap(),
        )
        .unwrap();
        let mut renderer = pollster::block_on(crate::Renderer::native(480, 800, &body)).unwrap();
        let render = |r: &mut crate::Renderer| {
            r.draw_at(0., 0., 5., super::super::ALL, 1.6).unwrap();
            r.read_rgba().unwrap()
        };
        let original = render(&mut renderer);
        let mut total = 0;
        let mut helpers = 0;
        for page in renderer.pages.iter().filter(|p| p.bit == HAIR) {
            let (region, start) = page.fibre.unwrap();
            let h = &body.hair[region];
            let count = CHUNK_GUIDES.min(h.anchors.len() - start);
            let roots = page.walk_roots.as_ref().unwrap();
            assert_eq!(roots.len(), 3 * count + 1);
            assert_eq!(roots[0] as usize, h.points);
            for i in 0..count {
                let guide = start + i;
                let (ids, w) = roots::decode(roots, i * h.points);
                assert_eq!(ids, h.anchors[guide]);
                helpers += usize::from(ids[0] < 8);
                for (actual, source) in w.into_iter().zip(h.weights[guide]) {
                    assert!((actual - source).abs() < 0.000031);
                }
            }
            total += count;
        }
        assert_eq!((total, helpers), (204_380, 11));
        let mut unique: Vec<_> = renderer
            .pages
            .iter()
            .filter(|p| p.bit == HAIR)
            .map(|p| &p.index)
            .collect();
        assert_eq!(unique.len(), 62);
        unique.sort_unstable();
        unique.dedup();
        let bytes: u64 = unique.iter().map(|index| index.size()).sum();
        assert_eq!((unique.len(), bytes), (20, 2_363_640));
        let dormant = body.hair.clone();
        let before = renderer.pages.clone();
        human_assembly::beard::activate(
            &mut body,
            &std::fs::read(root.join("beard/guides.bin")).unwrap(),
        )
        .unwrap();
        let banks = ["Cheeks", "Jaw and chin", "Upper lip"];
        renderer.replace_groom_regions(&body.hair, &banks).unwrap();
        for p in before {
            assert!(renderer.pages.iter().any(|q| q.vertex == p.vertex
                && q.index == p.index
                && q.walk_roots == p.walk_roots));
        }
        let active = render(&mut renderer);
        assert!(active != original);
        renderer.replace_groom(&body.hair).unwrap();
        assert!(render(&mut renderer) == active);
        renderer.replace_groom_regions(&dormant, &banks).unwrap();
        assert!(render(&mut renderer) == original);
        renderer.replace_groom(&[]).unwrap();
        assert!(renderer.pages.iter().all(|p| p.bit != HAIR));
    }

    #[test]
    fn packed_vertices_are_identical_with_and_without_shared_indices() {
        for length in 2..=MAX_POINTS {
            let points: Vec<_> = (0..length).map(|i| [i as f32, 0., 0.]).collect();
            let radii = [0.00003; MAX_POINTS];
            let mut ordinary = Batch::default();
            let mut shared = Batch::default();
            strand(&mut ordinary, &points, &radii, 0.4, 0, true);
            strand(&mut shared, &points, &radii, 0.4, 0, false);
            assert_eq!(ordinary.vertices, shared.vertices);
            assert_eq!(ordinary.indices.len(), 6 * (length - 1));
            assert!(shared.indices.is_empty());
            for (i, pair) in shared.vertices.chunks_exact(2).enumerate() {
                let progress = unorm(i as f32 / (length - 1) as f32);
                assert_eq!(pair[0][5].to_ne_bytes()[2], progress);
            }
        }
    }

    #[test]
    fn clipping_keeps_the_final_direction_without_degenerate_faces() {
        let mut batch = Batch::default();
        let root = [0.; 3];
        let tip = [0., 0., 0.003];
        let widths = [0.00003; 3];
        strand(&mut batch, &[root; 3], &widths, 0.4, 0, true);
        assert!(batch.vertices.is_empty() && batch.indices.is_empty());
        strand(&mut batch, &[root, tip, tip], &widths, 0.4, 0, true);
        assert_eq!(batch.vertices.len(), 4);
        assert_eq!(batch.indices.len(), 6);
        assert_eq!(batch.vertices[2][2], tip[2].to_bits());
    }

    #[test]
    fn mixed_trim_and_collapsed_guides_keep_both_ribbon_sides_attached() {
        let mut batch = Batch::default();
        let mut roots = roots::Roots::default();
        for (i, end) in [2, 1, 5, 3].into_iter().enumerate() {
            let points: [_; 5] = std::array::from_fn(|p| [p.min(end - 1) as f32, 0., 0.]);
            let active = strand(&mut batch, &points, &[0.00003; 5], 0.4, 0, true);
            if active != 0 {
                roots
                    .push([8 + i as u32, 12, 13], [1., 0., 0.], active)
                    .unwrap();
            }
        }
        let table = roots.take();
        let expected = [8, 8, 10, 10, 10, 10, 10, 11, 11, 11];
        assert_eq!(batch.vertices.len(), 2 * expected.len());
        for vertex in 0..batch.vertices.len() {
            let (ids, _) = roots::decode(&table, vertex / 2);
            assert_eq!(ids, [expected[vertex / 2], 12, 13]);
        }
    }

    #[test]
    fn tips_survive_radius_quantization() {
        for nm in [0, 129, 650, 14239, 59000, 250000] {
            let r = nm as f32 * 1e-9;
            let (coarse, fine) = pack_radius(r);
            let decoded = (f32::from(coarse) - 1. + f32::from(fine) / 255.) * MAX_RADIUS_M / 126.;
            assert!(coarse > 0 && (decoded - r).abs() < 4e-9);
        }
    }

    #[test]
    fn every_groom_pigment_matches_the_reviewed_registry() {
        let mut names = std::collections::BTreeSet::new();
        let table = include_str!("../../../../research/hair.csv");
        for row in table.lines().skip(1) {
            let mut cells = row.split(',');
            let name = cells.next().unwrap();
            assert!(names.insert(name));
            let expected = cells.nth(5).unwrap().parse::<f32>().unwrap();
            assert_eq!(
                pigment(name).unwrap().to_bits(),
                expected.to_bits(),
                "{name}"
            );
        }
        assert_eq!(names.len(), 22);
    }

    #[test]
    fn region_pigment_changes_albedo() {
        let lash = pigment("Upper lashes L").unwrap();
        assert_eq!(lash, 0.76);
        let light = pigment("Fine facial hair").unwrap();
        assert_eq!(light, 0.28);
        assert!(pigment("missing").is_err());
        let (dark, roughness) = material(lash, 0.);
        assert!(material(light, 0.).0.to_ne_bytes()[0] > dark.to_ne_bytes()[0]);
        assert_eq!(roughness, 94);
        assert_eq!(dark.to_ne_bytes()[3], 7);
    }

    #[test]
    fn each_guide_has_separate_tapered_geometry() {
        let mut batch = Batch::default();
        for i in 0..2 {
            strand(
                &mut batch,
                &[[0.; 3], [0., 1., 0.], [1., 2., 0.]],
                &[40e-6, 20e-6, 1e-6],
                0.7,
                i,
                true,
            );
        }
        assert_eq!(batch.vertices.len(), 12);
        assert_eq!(batch.indices.len(), 24);
        assert!(batch.indices[..12].iter().all(|&i| i < 6));
        assert!(batch.indices[12..].iter().all(|&i| (6..12).contains(&i)));
        for pair in batch.vertices.chunks_exact(2) {
            assert_eq!(pair[0][..3], pair[1][..3]);
            assert_eq!(
                pair[0][3].to_ne_bytes()[3] as i8,
                -(pair[1][3].to_ne_bytes()[3] as i8)
            );
        }
    }

    #[test]
    #[ignore = "requires private Blender assembly"]
    fn measured_fibres_keep_centres_and_radii() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/assembly");
        let source = human_assembly::load_reader(
            &std::fs::read_to_string(data.join("manifest.json")).unwrap(),
            std::fs::File::open(data.join("data.bin")).unwrap(),
        )
        .unwrap();
        let mut total = 0;
        let mut batch = Batch::default();
        for h in &source.hair {
            let shade = pigment(&h.name).unwrap();
            let guides = h
                .positions
                .chunks_exact(h.points)
                .zip(h.radii.chunks_exact(h.points));
            for (points, radii) in guides {
                batch.vertices.clear();
                batch.indices.clear();
                strand(&mut batch, points, radii, shade, total, true);
                for ((pair, xyz), &radius) in batch.vertices.chunks_exact(2).zip(points).zip(radii)
                {
                    assert_eq!(pair[1][..3], xyz.map(f32::to_bits));
                    let coarse = pair[1][3].to_ne_bytes()[3];
                    let fine = pair[1][5].to_ne_bytes()[3];
                    let decoded =
                        (f32::from(coarse) - 1. + f32::from(fine) / 255.) * MAX_RADIUS_M / 126.;
                    assert!(decoded > 0. && (decoded - radius).abs() < 4e-9);
                    total += 1;
                }
            }
        }
        assert_eq!(total, 1_433_542);
    }
}
