//! Direct generation for whole rigid layers. The manifest supplies draw
//! order and inventory only. No file bytes enter this upload path.
use super::{BakeManifest, Chunk, Layer, Page, Renderer, Slice, fields};
use crate::pages::{Batch, LIMIT, prepare};
use glam::Vec3;
use human_assembly::Mesh;
use human_procedural::{Surface, bone, forefoot, ribs, sternum, tarsals};
use wgpu::{self as gpu, util::DeviceExt};

#[cfg(feature = "generated-bones")]
mod extra;

const FOOT: usize = 4;
const HAND: usize = 5;
const THORAX: usize = 24;

impl BakeManifest {
    /// Number of consecutive files replaced by one generator invocation.
    /// A mixed file or a request in the middle of a layer is ineligible.
    pub fn generated_count(&self, i: usize) -> usize {
        if !self.procedural() {
            return 0;
        }
        let layer = self.chunk_mask(i).trailing_zeros() as usize;
        let expected = match layer {
            FOOT => "Foot",
            HAND => "Hand",
            THORAX => "Thorax",
            #[cfg(feature = "generated-bones")]
            _ => match extra::label(layer) {
                Some(label) => label,
                None => return 0,
            },
            #[cfg(not(feature = "generated-bones"))]
            _ => return 0,
        };
        let bit = 1 << layer;
        if self.0.inventory.layers[layer].name != expected
            || (i > 0 && self.chunk_mask(i - 1) & bit != 0)
        {
            return 0;
        }
        let mut end = i;
        while self.chunk_mask(end) & bit != 0 {
            if self.0.chunks[end]
                .pages
                .iter()
                .any(|p| p.layer != layer || p.transparent)
            {
                return 0;
            }
            end += 1;
        }
        end - i
    }
}

// Some generators retain a mix of quads and triangles during edge
// collapse. Preserve those polygon IDs from the same invocation.
struct Bone {
    name: String,
    surface: Surface,
    polygons: Option<Vec<u32>>,
}

fn surfaces(layer: usize) -> Result<Vec<Bone>, String> {
    let mut meshes = match layer {
        FOOT => {
            let mut foot = tarsals::generate();
            foot.extend(forefoot::generate());
            foot
        }
        HAND => bone::hands(),
        THORAX => {
            let mut chest = ribs::generate();
            chest.extend(sternum::generate());
            chest
        }
        #[cfg(feature = "generated-bones")]
        _ => return extra::generate(layer),
        #[cfg(not(feature = "generated-bones"))]
        _ => return Err("Unsupported generated layer".into()),
    };
    meshes.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    Ok(meshes
        .into_iter()
        .map(|(name, surface)| Bone {
            name,
            surface,
            polygons: None,
        })
        .collect())
}

// Build the same material and normal inputs as the baker before any page
// splits. This keeps a polygon's shading continuous across tessellation
// diagonals and preserves first-use ordering for the packed vertex stream.
fn prepare_bone(layer: usize, inventory: &Layer, bone: Bone) -> Result<Batch, String> {
    let Bone {
        name,
        surface,
        polygons,
    } = bone;
    let polygon_indices = if let Some(ids) = polygons {
        if ids.len() != surface.triangles.len() {
            return Err("Missing generated polygon groups".into());
        }
        ids
    } else {
        match layer {
            FOOT => (0..surface.triangles.len())
                .map(|i| (i / 2) as u32)
                .collect(),
            HAND => bone::polygon_ids(&name, &surface),
            THORAX if name == "Sternum" => sternum::polygon_ids(&name, &surface),
            THORAX => ribs::polygon_ids(&name, &surface),
            _ => return Err("Unsupported generated bone".into()),
        }
    };
    let polygons = *polygon_indices.last().ok_or("Empty generated bone")? as usize + 1;
    let mesh = Mesh {
        name,
        layer: inventory.name.clone(),
        normals: Vec::new(),
        original_vertices: surface.vertices.len(),
        original_triangles: surface.triangles.len(),
        original_slots: 1,
        vertices: surface.vertices,
        triangles: surface.triangles,
        polygon_indices,
        material_slots: vec![0; polygons],
        materials: vec![Some("Ivory".into())],
    };
    prepare(
        &mesh,
        None,
        None,
        0,
        fields::Inputs {
            codes: Some(&[]),
            ..Default::default()
        },
    )
}

// The writer emits batches in order and reverses the pages *within* each
// batch. Reading all pages backwards therefore consumes the last batch first.
// Keep the bones inside each batch in their original order. The rigid path
// has one vertex per source vertex, with no material seam duplication.
fn reverse_batches<T>(
    items: &mut [T],
    limit: usize,
    size: impl Fn(&T) -> usize,
) -> Result<(), String> {
    let mut start = 0;
    let mut used = 0;
    for i in 0..items.len() {
        let bytes = size(&items[i]);
        if bytes > limit {
            return Err("Generated bone exceeds the writer batch limit".into());
        }
        if bytes > limit - used {
            items[start..i].reverse();
            start = i;
            used = 0;
        }
        used += bytes;
    }
    if start != 0 {
        items[start..].reverse();
        items.reverse();
    }
    Ok(())
}

fn pieces(
    layer: usize,
    inventory: &Layer,
) -> Result<Corners<impl ExactSizeIterator<Item = Result<Batch, String>> + '_>, String> {
    let mut meshes = surfaces(layer)?;
    let vertices: usize = meshes.iter().map(|s| s.surface.vertices.len()).sum();
    let triangles: usize = meshes.iter().map(|s| s.surface.triangles.len()).sum();
    if meshes.len() != inventory.meshes
        || vertices != inventory.vertices
        || triangles != inventory.triangles
        || meshes.windows(2).any(|pair| pair[0].name == pair[1].name)
    {
        return Err(format!("Generated {} inventory mismatch", inventory.name));
    }
    reverse_batches(&mut meshes, LIMIT, |bone| {
        bone.surface.vertices.len() * 24 + bone.surface.triangles.len() * 12
    })?;
    Ok(Corners::new(
        meshes
            .into_iter()
            .map(move |bone| prepare_bone(layer, inventory, bone)),
    ))
}

struct Corners<I> {
    bones: I,
    bone: Batch,
    offset: usize,
    local: Vec<u32>,
}

impl<I: ExactSizeIterator<Item = Result<Batch, String>>> Corners<I> {
    fn new(bones: I) -> Self {
        Self {
            bones,
            bone: Batch::default(),
            offset: 0,
            local: Vec::new(),
        }
    }

    fn is_empty(&self) -> bool {
        self.bones.len() == 0 && self.offset == self.bone.indices.len()
    }

    // Use the writer's triangle boundaries, preserving first-use order
    // and duplicating shared vertices only where a page crosses a bone.
    fn write_page(&mut self, vertices: &mut [u8], indices: &mut [u8]) -> Result<[Vec3; 2], String> {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let mut count = 0usize;
        let mut remaining = indices;
        while !remaining.is_empty() {
            if self.offset == self.bone.indices.len() {
                self.bone = self.bones.next().ok_or("Missing generated page")??;
                self.offset = 0;
            }
            let source = &self.bone.indices[self.offset..];
            let n = source.len().min(remaining.len() / 2);
            let (dest, tail) = remaining.split_at_mut(n * 2);
            let base = count;
            if self.offset == 0 && n == source.len() {
                // prepare() has already packed an intact bone in first-use
                // order. Only its local index base changes.
                count += self.bone.vertices.len();
                vertices
                    .get_mut(base * 24..count * 24)
                    .ok_or("Generated page vertex overflow")?
                    .copy_from_slice(bytemuck::cast_slice(&self.bone.vertices));
                for (&i, out) in source.iter().zip(dest.chunks_exact_mut(2)) {
                    out.copy_from_slice(&((base + i as usize) as u16).to_le_bytes());
                }
            } else {
                self.local.clear();
                self.local.resize(self.bone.vertices.len(), u32::MAX);
                for (&i, out) in source[..n].iter().zip(dest.chunks_exact_mut(2)) {
                    let id = &mut self.local[i as usize];
                    if *id == u32::MAX {
                        *id = count as u32;
                        vertices
                            .get_mut(count * 24..count * 24 + 24)
                            .ok_or("Generated page vertex overflow")?
                            .copy_from_slice(bytemuck::bytes_of(&self.bone.vertices[i as usize]));
                        count += 1;
                    }
                    out.copy_from_slice(&(*id as u16).to_le_bytes());
                }
            }
            self.offset += n;
            remaining = tail;
        }
        if count * 24 != vertices.len() {
            return Err("Generated page topology mismatch".into());
        }
        for bytes in vertices.chunks_exact(24) {
            let p = Vec3::from_array(std::array::from_fn(|k| {
                f32::from_le_bytes(bytes[4 * k..4 * k + 4].try_into().unwrap())
            }));
            if !p.is_finite() {
                return Err("Invalid generated position".into());
            }
            lo = lo.min(p);
            hi = hi.max(p);
        }
        Ok([lo, hi])
    }
}

// Fill from the end to consume source triangles forwards without a layer
// copy. The zero-filled tail of an odd triangle count supplies alignment.
fn pack_chunk(
    index: usize,
    chunk: &Chunk,
    pieces: &mut Corners<impl ExactSizeIterator<Item = Result<Batch, String>>>,
) -> Result<(Vec<u8>, Vec<Slice>), String> {
    let mut bytes = vec![0u8; chunk.bytes];
    let mut slices = Vec::with_capacity(chunk.pages.len());
    let mut end = chunk.bytes;
    for draw in chunk.pages.iter().rev() {
        let start = end
            .checked_sub(draw.size())
            .ok_or("Generated chunk length mismatch")?;
        let indices = start + 24 * draw.vertices;
        let (vertices, local) = bytes[start..end].split_at_mut(indices - start);
        let [lo, hi] = pieces.write_page(vertices, &mut local[..6 * draw.triangles])?;
        // A neutral bone transform in the reference can round coordinates
        // differently. Check both corners to within one micrometre.
        let [min, max] = draw.bounds.map(Vec3::from);
        if !lo.abs_diff_eq(min, 1e-6) || !hi.abs_diff_eq(max, 1e-6) {
            return Err("Generated page bounds mismatch".into());
        }
        slices.push(Slice {
            chunk: index,
            full: false,
            first_index: 0,
            start: start as u64,
            indices: indices as u64,
            end: end as u64,
            center: (hi + lo) * 0.5,
            extent: (hi - lo) * 0.5 + Vec3::splat(0.0001),
        });
        end = start;
    }
    if end != 0 {
        return Err("Generated chunk length mismatch".into());
    }
    slices.reverse();
    Ok((bytes, slices))
}

impl Renderer {
    /// Generate and submit a complete rigid layer as a single operation. All
    /// buffers remain local until every page passes validation. On failure
    /// dropping them leaves both the display and stream cursor untouched.
    pub fn generate_baked(&mut self, i: usize) -> Result<(), String> {
        let stream = self
            .loading
            .as_mut()
            .ok_or("No static upload in progress")?;
        let count = stream.manifest.generated_count(i);
        if !stream.accepts(i, count) || cfg!(target_endian = "big") {
            return Err(format!(
                "Unsupported or out-of-order generated layer at {i}"
            ));
        }
        let doc = &stream.manifest.0;
        let layer = doc.chunks[i].pages[0].layer;
        let mut parts = pieces(layer, &doc.inventory.layers[layer])?;
        let mut pending = Vec::new();
        for index in (i..i + count).rev() {
            let chunk = &doc.chunks[index];
            let (contents, slices) = pack_chunk(index, chunk, &mut parts)?;
            let buffer = self
                .device
                .create_buffer_init(&gpu::util::BufferInitDescriptor {
                    label: Some("Generated rigid anatomy"),
                    usage: gpu::BufferUsages::VERTEX | gpu::BufferUsages::INDEX,
                    contents: &contents,
                });
            for (page, (draw, mut slice)) in chunk.pages.iter().zip(slices).enumerate().rev() {
                slice.first_index = stream.manifest.layer_index(index, page);
                pending.push(Page {
                    head_visible: draw.bounds[1][1] >= super::super::HEAD_MIN,
                    head_indices: None,
                    fibre: None,
                    walk_roots: None,
                    vertex: buffer.clone(),
                    index: buffer.clone(),
                    index_format: gpu::IndexFormat::Uint16,
                    count: (draw.triangles * 3) as u32,
                    bit: 1 << layer,
                    transparent: false,
                    baked: Some(slice),
                });
            }
        }
        if !parts.is_empty() {
            return Err("Unexpected trailing generated pages".into());
        }
        drop(parts);
        pending.reverse();
        self.pages.extend(pending);
        stream.commit(&mut self.pages, i, count);
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::Lod;
    use crate::pages::bake::{Document, Draw, Inventory, PROCEDURAL_VERSION, SURFACE_VERSION};
    use sha2::{Digest, Sha256};
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    #[test]
    fn restore_source_order_across_writer_batches() {
        let mut items = [2, 4, 1, 3, 6, 5];
        reverse_batches(&mut items, 6, |&size| size).unwrap();
        assert_eq!(items, [5, 6, 1, 3, 2, 4]);
        reverse_batches(&mut items, 21, |&size| size).unwrap();
        assert_eq!(items, [5, 6, 1, 3, 2, 4]);
        assert!(reverse_batches(&mut [7], 6, |&size| size).is_err());
    }

    #[test]
    fn only_complete_procedural_layers_are_generated() {
        let layers = (0..25)
            .map(|i| Layer {
                name: match i {
                    FOOT => "Foot",
                    HAND => "Hand",
                    THORAX => "Thorax",
                    _ => "Other",
                }
                .into(),
                meshes: 1,
                vertices: 3,
                triangles: 1,
            })
            .collect();
        let chunks = [0, FOOT, FOOT, HAND, THORAX]
            .into_iter()
            .map(|layer| Chunk {
                bytes: 80,
                sha256: String::new(),
                pages: vec![Draw {
                    layer,
                    transparent: false,
                    vertices: 3,
                    triangles: 1,
                    bounds: [[0.; 3]; 2],
                }],
            })
            .collect();
        let mut manifest = BakeManifest(Document {
            version: PROCEDURAL_VERSION,
            lod: "full".into(),
            inventory: Inventory {
                layers,
                regions: 0,
                strands: 0,
                points: 0,
                geometry_bytes: 0,
                upgraded: 0,
                sampled_skin: false,
                sampled_tissues: false,
            },
            chunks,
            editable: vec![],
            frames: vec![],
            scalp: vec![],
        });
        assert_eq!(
            (0..6)
                .map(|i| manifest.generated_count(i))
                .collect::<Vec<_>>(),
            [0, 2, 0, 1, 1, 0]
        );
        manifest.0.version = SURFACE_VERSION;
        assert_eq!(manifest.generated_count(1), 0);
        manifest.0.version = PROCEDURAL_VERSION;
        let hand = manifest.0.chunks[3].pages.pop().unwrap();
        manifest.0.chunks[2].pages.push(hand);
        assert_eq!(manifest.generated_count(1), 0);
        assert_eq!(manifest.generated_count(2), 0);
        manifest.0.chunks[4].pages[0].transparent = true;
        assert_eq!(manifest.generated_count(4), 0);
    }

    #[test]
    fn generated_draw_uses_local_indices_and_aligned_bounds() {
        let chunk = Chunk {
            bytes: 80,
            sha256: String::new(),
            pages: vec![Draw {
                layer: FOOT,
                transparent: false,
                vertices: 3,
                triangles: 1,
                bounds: [[0.; 3], [1., 1., 0.]],
            }],
        };
        let triangle = || Batch {
            vertices: [Vec3::ZERO, Vec3::X, Vec3::Y]
                .map(|p| crate::pages::vertex(p.to_array(), Vec3::Z, [255; 4], [0; 4]))
                .into(),
            indices: vec![0, 1, 2],
        };
        let (data, slices) = pack_chunk(
            0,
            &chunk,
            &mut Corners::new(std::iter::once(Ok(triangle()))),
        )
        .unwrap();
        assert_eq!(&data[72..], &[0, 0, 1, 0, 2, 0, 0, 0]);
        let page = &slices[0];
        assert_eq!((page.start, page.indices, page.end), (0, 72, 80));
        assert_eq!(page.center, Vec3::new(0.5, 0.5, 0.));
        assert_eq!(page.extent, page.center + Vec3::splat(0.0001));
        let mut invalid = triangle();
        invalid.vertices[0][1] = f32::NAN.to_bits();
        assert!(pack_chunk(0, &chunk, &mut Corners::new(std::iter::once(Ok(invalid)))).is_err());
        assert!(pack_chunk(0, &chunk, &mut Corners::new(std::iter::empty())).is_err());
    }

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/calibrated-raw/bake")
    }

    fn verified(lod: Lod) -> BakeManifest {
        let file = root().join(format!("{}.json", super::super::name(lod)));
        BakeManifest::verified(&fs::read_to_string(file).unwrap(), lod).unwrap()
    }

    #[test]
    #[ignore = "requires private calibrated raw pages"]
    fn generated_layout_matches_both_detail_levels() {
        let mut totals = vec![];
        let mut failed = Vec::new();
        for lod in [Lod::Viewport, Lod::Full] {
            let m = verified(lod);
            let mut total = 0;
            for i in 0..m.count() {
                let n = m.generated_count(i);
                if n == 0 {
                    continue;
                }
                let layer = m.0.chunks[i].pages[0].layer;
                let inventory = &m.0.inventory.layers[layer];
                let mut parts = pieces(layer, inventory).unwrap();
                let mut worst = 0.0f32;
                let mut normals = 0;
                let mut normal_peak = 0;
                for j in (i..i + n).rev() {
                    let chunk = &m.0.chunks[j];
                    let (actual, slices) = pack_chunk(j, chunk, &mut parts).unwrap();
                    let path = root().join(format!("{}-{j:03}.bin", m.0.lod));
                    let expected = fs::read(path).unwrap();
                    assert_eq!(format!("{:x}", Sha256::digest(&expected)), chunk.sha256);
                    assert_eq!(actual.len(), expected.len());
                    total += actual.len();
                    for ((vertices, indices), slice) in m.byte_ranges(j).zip(slices) {
                        assert_eq!(
                            (slice.start, slice.indices),
                            (vertices.start as u64, indices.start as u64)
                        );
                        let end = slice.end as usize;
                        assert!(
                            actual[indices.start..end] == expected[indices.start..end],
                            "index order changed"
                        );
                        for (a, b) in actual[vertices.clone()]
                            .chunks_exact(24)
                            .zip(expected[vertices].chunks_exact(24))
                        {
                            let point = |v: &[u8]| {
                                Vec3::from_array(std::array::from_fn(|k| {
                                    f32::from_le_bytes(v[4 * k..4 * k + 4].try_into().unwrap())
                                }))
                            };
                            worst = worst.max(point(a).distance(point(b)));
                            assert_eq!(a[16..], b[16..], "Ivory material");
                            normals += usize::from(a[12..16] != b[12..16]);
                            for k in 12..15 {
                                normal_peak = normal_peak.max((a[k] as i8).abs_diff(b[k] as i8));
                            }
                        }
                    }
                }
                assert!(parts.is_empty());
                eprintln!(
                    "{lod:?} {}: max {:.8} mm, {normals} packed normal differences, peak {normal_peak}",
                    inventory.name,
                    worst * 1000.
                );
                if !(worst < 1e-6 && normals < inventory.vertices / 50 && normal_peak <= 5) {
                    failed.push(format!("{lod:?} {}", inventory.name));
                }
            }
            totals.push(total);
        }
        let expected = 44_433_916;
        #[cfg(feature = "generated-bones")]
        let expected = expected + extra::GPU_BYTES;
        assert_eq!(totals, [expected, expected]);
        assert!(failed.is_empty(), "Surface precision failure: {failed:?}");
    }

    #[test]
    #[ignore = "requires private calibrated raw pages and wgpu"]
    fn generated_stream_rolls_back_and_renders() {
        let file = fs::File::open(root().join("edit.bin")).unwrap();
        let body = human_assembly::editable::load(file).unwrap();
        let views = [
            (FOOT, 4.5, 0.08),
            (HAND, 2.5, 0.77),
            (THORAX, 4.5, 1.33),
            #[cfg(feature = "generated-bones")]
            (extra::ARM, 2., 1.1),
            #[cfg(feature = "generated-bones")]
            (extra::DENTITION, 9., 1.55),
            #[cfg(feature = "generated-bones")]
            (extra::HYOID, 10., 1.5),
            #[cfg(feature = "generated-bones")]
            (extra::SHOULDER, 3., 1.40),
            #[cfg(feature = "generated-spine")]
            (extra::SPINE, 2., 1.2),
        ];
        let capture = |generate: bool| {
            let manifest = verified(Lod::Viewport);
            let bytes = manifest.0.inventory.geometry_bytes;
            let count = manifest.count();
            let mut gpu =
                pollster::block_on(Renderer::native_baked(480, 480, &body, manifest)).unwrap();
            assert!(gpu.generate_baked(5).is_err());
            let mut i = 0;
            while i < count {
                let n = gpu.loading.as_ref().unwrap().manifest.generated_count(i);
                if generate && n > 0 {
                    if n == 2 {
                        // Fail after allocating the first chunk. Retrying the
                        // whole layer must not duplicate any pages or draws.
                        let previous = gpu.geometry_bytes();
                        let bounds =
                            gpu.loading.as_ref().unwrap().manifest.0.chunks[i].pages[0].bounds;
                        gpu.loading.as_mut().unwrap().manifest.0.chunks[i].pages[0].bounds =
                            [[0.; 3]; 2];
                        assert!(gpu.generate_baked(i).is_err());
                        assert_eq!(gpu.geometry_bytes(), previous);
                        assert_eq!(gpu.loading.as_ref().unwrap().next, i);
                        gpu.loading.as_mut().unwrap().manifest.0.chunks[i].pages[0].bounds = bounds;
                    }
                    gpu.generate_baked(i).unwrap();
                    assert!(gpu.generate_baked(i).is_err());
                    i += n;
                } else {
                    let raw = fs::read(root().join(format!("viewport-{i:03}.bin"))).unwrap();
                    gpu.upload_baked(i, &raw).unwrap();
                    i += 1;
                }
            }
            gpu.finish_baked().unwrap();
            super::super::tests::assert_baked_inventory(&gpu, bytes);
            views.map(|(layer, zoom, focus)| {
                gpu.draw_at(0.35, 0.28, zoom, 1 << layer, focus).unwrap();
                gpu.read_rgba().unwrap()
            })
        };
        let reference = capture(false);
        let generated = capture(true);
        for ((layer, _, _), (a, b)) in views.into_iter().zip(reference.into_iter().zip(generated)) {
            let delta: u64 = a
                .iter()
                .zip(&b)
                .map(|(x, y)| u64::from(x.abs_diff(*y)))
                .sum();
            let changed = a
                .chunks_exact(4)
                .zip(b.chunks_exact(4))
                .filter(|(x, y)| x != y)
                .count();
            let mean = delta as f64 / (480. * 480. * 3.);
            eprintln!(
                "Layer {layer}, changed pixels {changed}/230400, mean absolute RGB difference {mean:.6}/255"
            );
            assert!(mean < 0.1);
        }
    }
}
