use super::*;
use crate::{
    ALL, HAIR,
    pages::{Batch, split_corners},
};
use human_assembly::{editable, load_reader, quality, states};
use std::{
    fs::{self, File},
    path::Path,
    time::Instant,
};

#[test]
fn static_ranges_are_atomic_and_finish_only_after_the_last_hole() {
    // Exercise stream bookkeeping without a GPU or private geometry.
    let mut stream = Stream {
        manifest: BakeManifest(Document {
            version: VERSION,
            lod: "full".into(),
            inventory: Inventory {
                layers: vec![],
                regions: 0,
                strands: 0,
                points: 0,
                geometry_bytes: 0,
                upgraded: 0,
                sampled_skin: false,
                sampled_tissues: false,
            },
            chunks: (0..5)
                .map(|_| Chunk {
                    bytes: 0,
                    sha256: String::new(),
                    pages: vec![],
                })
                .collect(),
            editable: vec![],
            frames: vec![],
            scalp: vec![],
        }),
        shader: None,
        next: 0,
        resident: None,
    };
    assert!(stream.accepts(0, 1));
    assert!(!stream.accepts(2, 2));
    stream.resident = Some(vec![false; stream.manifest.count()]);
    assert!(!stream.accepts(0, 0));
    assert!(!stream.accepts(4, 2));
    assert!(!stream.accepts(usize::MAX, 1));
    assert!(stream.accepts(2, 2));
    stream.commit(&mut [], 2, 2);
    assert_eq!(stream.next, 0);
    for (first, count) in [(2, 1), (3, 1), (1, 2), (3, 2), (0, 5)] {
        assert!(!stream.accepts(first, count));
    }
    stream.commit(&mut [], 4, 1);
    stream.commit(&mut [], 0, 1);
    assert_eq!(stream.next, 1);
    assert!(stream.accepts(1, 1));
    stream.commit(&mut [], 1, 1);
    assert_eq!(stream.next, stream.manifest.count());
    assert!((0..5).all(|i| !stream.accepts(i, 1)));
}

#[test]
fn prepared_upload_keeps_the_digest_with_the_original_bytes() {
    assert!(pollster::block_on(Renderer::prepare_baked(0, vec![])).is_err());
    let file = pollster::block_on(Renderer::prepare_baked(7, b"abc".to_vec())).unwrap();
    assert_eq!(file.index, 7);
    assert_eq!(file.bytes, b"abc");
    assert_eq!(
        file.digest,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
#[ignore = "requires the private fitted raw bake"]
fn only_lazy_startup_accepts_a_complete_t02_omission() {
    let dir = std::env::var_os("HGP_BAKE_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/fitted-e-raw/bake")
        });
    let mut body = editable::load(File::open(dir.join("edit.bin")).unwrap()).unwrap();
    let raw = fs::read_to_string(dir.join("full.json")).unwrap();
    let manifest = || BakeManifest::verified(&raw, Lod::Full).unwrap();
    assert!(manifest().begin(&body).is_ok());
    assert!(manifest().begin_lazy(&body).is_ok());

    // Keep the original pinned metadata. T02 precedes both ocular meshes and
    // skin in the compact material stream, so remove only its leading samples.
    let shell = &mut body.meshes[57];
    let prefix = 3 * shell.original_vertices * shell.original_slots;
    shell.vertices.clear();
    shell.triangles.clear();
    shell.polygon_indices.clear();
    shell.material_slots.clear();
    assert!(manifest().begin_lazy(&body).is_err());
    let mut samples = body.tissue_attributes.take().unwrap().split_off(prefix);
    assert!(manifest().begin_lazy(&body).is_err());
    assert_eq!(samples.len(), editable::EXTERIOR_TISSUE_BYTES);
    let last = samples.pop().unwrap();
    body.tissue_attributes = Some(samples);
    assert!(manifest().begin_lazy(&body).is_err());
    body.tissue_attributes.as_mut().unwrap().push(last);
    assert!(manifest().begin(&body).is_err());
    assert!(manifest().begin_lazy(&body).is_ok());
    let viewport = fs::read_to_string(dir.join("viewport.json")).unwrap();
    BakeManifest::verified(&viewport, Lod::Viewport)
        .unwrap()
        .begin_lazy(&body)
        .unwrap();

    let omitted = body.meshes[57].clone();
    let corruptions: &[fn(&mut human_assembly::Mesh)] = &[
        |m| m.name.clear(),
        |m| m.original_vertices -= 1,
        |m| m.original_triangles -= 1,
        |m| m.original_slots -= 1,
        |m| m.materials.clear(),
        |m| m.vertices.push([0.; 3]),
        |m| m.normals.push([0.; 3]),
        |m| m.triangles.push([0; 3]),
        |m| m.polygon_indices.push(0),
        |m| m.material_slots.push(0),
    ];
    for corrupt in corruptions {
        corrupt(&mut body.meshes[57]);
        assert!(manifest().begin_lazy(&body).is_err());
        body.meshes[57] = omitted.clone();
    }
    body.meshes.swap(56, 57);
    assert!(manifest().begin_lazy(&body).is_err());
    body.meshes.swap(56, 57);
    for id in [1000, 1001, 1652] {
        let vertex = body.meshes[id].vertices.pop().unwrap();
        assert!(manifest().begin_lazy(&body).is_err());
        body.meshes[id].vertices.push(vertex);
    }
    assert!(manifest().begin_lazy(&body).is_ok());
}

#[test]
fn local_indices_preserve_every_packed_corner() {
    // Cross both the 16-bit limit and a seam shared by two pages.
    let vertices: Vec<_> = (0..65_541u32)
        .map(|i| [i, i + 7, !i, i * 3, i / 2, i % 3])
        .collect();
    let mut indices: Vec<_> = (0..65_535u32).collect();
    indices.extend([0, 1, 65_535, 65_535, 1, 65_536, 65_537, 65_538, 65_539]);
    let batch = Batch { vertices, indices };
    let split = split_corners(&batch, MAX_CHUNK, MAX_VERTICES);
    assert_eq!(split.len(), 2);
    assert_eq!(split[0].vertices.len(), MAX_VERTICES);
    let actual = split.iter().flat_map(|part| {
        part.indices
            .iter()
            .map(|&i| part.vertices[u16::try_from(i).unwrap() as usize])
    });
    assert!(actual.eq(batch.indices.iter().map(|&i| batch.vertices[i as usize])));
}

#[test]
fn projection_rejects_only_outside_bounds() {
    let mut camera = crate::camera(0., 0., 1., 1., false, 0.);
    camera[0][3] = 1.;
    let mut page = Slice {
        full: false,
        first_index: 0,
        chunk: 0,
        start: 0,
        indices: 24,
        end: 32,
        center: Vec3::new(1.2, 0., 0.),
        extent: Vec3::splat(0.2),
    };
    assert!(page.visible(&camera));
    page.center.x = 1.21;
    assert!(!page.visible(&camera));
    camera[3][0] = 0.1;
    assert!(page.visible(&camera));
}

fn load(root: &Path, lod: Lod, key: Option<&str>) -> Assembly {
    let mut body = load_reader(
        &fs::read_to_string(root.join("assembly/manifest.json")).unwrap(),
        File::open(root.join("assembly/data.bin")).unwrap(),
    )
    .unwrap();
    if let Some(k) = key {
        states::apply(
            &mut body,
            k,
            &fs::read(root.join(format!("{k}.bin"))).unwrap(),
        )
        .unwrap();
    }
    if lod == Lod::Full {
        quality::apply_reader(
            &mut body,
            &fs::read_to_string(root.join("quality_mesh/render.json")).unwrap(),
            File::open(root.join("quality_mesh/render.bin")).unwrap(),
            key,
        )
        .unwrap();
        body.render_tissue_attributes = Some(fs::read(root.join("tissue/render.bin")).unwrap());
    }
    body.skin_attributes = Some(fs::read(root.join("skin/attributes.bin")).unwrap().into());
    body.tissue_attributes = Some(fs::read(root.join("tissue/attributes.bin")).unwrap());
    body
}

fn compare(cold: &mut Renderer, baked: &mut Renderer, layers: bool) {
    let mut views = vec![
        (0.35, 0.15, 1., ALL, 0.865, [0., 0.], 1.),
        (0., 0., 6., ALL, 1.6, [0., 0.], 1.),
        (-0.7, 0.17, 10., HAIR - 1, 1.6, [0.25, -0.35], 1.03),
        (0.2, -0.3, 3., (1 << 19) - 1, 0.45, [-0.2, 0.45], 0.95),
        (0.1, 0., 5., 0, 0.9, [0., 0.], 1.),
        (std::f32::consts::PI, 0., 1., ALL, 0.865, [0., 0.], 1.),
        (
            std::f32::consts::FRAC_PI_2,
            0.1,
            2.,
            0x7ff,
            1.2,
            [0.21, 0.1],
            1.,
        ),
        (-0.23, 0.1, 16., ALL, 1.59, [-0.27, 0.01], 1.),
    ];
    if layers {
        for i in 0..26 {
            views.push((0.4, 0., 1., 1 << i, 0.865, [0., 0.], 1.));
        }
    }
    for (yaw, pitch, zoom, mask, focus, pan, scale) in views {
        let draw = |r: &mut Renderer| {
            r.draw_scaled(
                yaw,
                pitch,
                zoom,
                mask,
                focus,
                pan,
                (scale - 1.) * 1.733392,
                [0.; 4],
            )
            .unwrap();
            r.read_rgba().unwrap()
        };
        let a = draw(cold);
        let b = draw(baked);
        let different = a.iter().zip(&b).filter(|(x, y)| x != y).count();
        assert_eq!(different, 0, "mask {mask:#x}, zoom {zoom}");
    }
}

// The manifest counts the untrimmed index stream of every ribbon draw.
// Shared groom layouts reduce allocation without removing any draw bytes.
pub(super) fn assert_baked_inventory(gpu: &Renderer, bytes: u64) {
    let mut logical = 0;
    let mut shared = 0;
    for (i, page) in gpu.pages.iter().enumerate() {
        logical += match &page.baked {
            Some(slice) => slice.end - slice.start,
            None => page.vertex.size() + page.index.size(),
        };
        if page.bit == HAIR && gpu.pages[..i].iter().any(|p| p.index == page.index) {
            shared += page.index.size();
        }
    }
    assert_eq!(logical, bytes);
    assert!(shared > 0);
    assert_eq!(gpu.geometry_bytes(), bytes - shared);
}

#[test]
#[ignore = "requires private fitted raw pages, fat capture and wgpu"]
fn lazy_reverse_stream_matches_ordered_full_detail_during_edits() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let dir = root.join("fitted-e-raw/bake");
    let raw = fs::read_to_string(dir.join("full.json")).unwrap();
    let manifest = || BakeManifest::verified(&raw, Lod::Full).unwrap();
    let file = |i| fs::read(dir.join(format!("full-{i:03}.bin"))).unwrap();
    let body = editable::load(File::open(dir.join("edit.bin")).unwrap()).unwrap();
    let mut presets = states::Presets::from_editable(body).unwrap();
    let (rest, _) = presets.stage("", &[], &[]).unwrap();
    let make = || pollster::block_on(Renderer::native_baked(320, 480, rest, manifest())).unwrap();
    let (mut strict, mut lazy) = (make(), make());
    lazy.enable_lazy().unwrap();
    assert!(lazy.enable_lazy().is_err());
    assert!(!lazy.baked_resident(usize::MAX));
    lazy.replace_groom_regions(&rest.hair, &[]).unwrap();
    lazy.draw(0., 0., 1., ALL).unwrap();
    let exterior = lazy.read_rgba().unwrap();
    let initial = lazy.geometry_bytes();
    let mut corrupted = file(1);
    corrupted[0] ^= 1;
    let prepared = pollster::block_on(Renderer::prepare_baked(1, corrupted)).unwrap();
    assert!(lazy.upload_prepared(prepared).is_err());
    assert_eq!(lazy.geometry_bytes(), initial);
    assert!(!lazy.baked_resident(1));

    let m = manifest();
    let mut steps = vec![];
    let mut first = 0;
    while first < m.count() {
        #[cfg(feature = "generated")]
        let n = m.generated_count(first);
        #[cfg(not(feature = "generated"))]
        let n = 0usize;
        steps.push((first, n));
        if n == 0 {
            strict.upload_baked(first, &file(first)).unwrap();
        }
        #[cfg(feature = "generated")]
        if n != 0 {
            strict.generate_baked(first).unwrap();
        }
        if first == 0 {
            assert!(strict.enable_lazy().is_err());
            assert!(strict.draw(0., 0., 1., ALL).is_err());
        }
        first += n.max(1);
    }
    strict.finish_baked().unwrap();
    let fat = fs::read(root.join("fat/32.bin")).unwrap();
    let (patch, _) = presets.stage("fat/32", &fat, &[]).unwrap();
    let look = crate::Appearance {
        shape: [0.25, -0.1, 0.1, 0.15],
        ..Default::default()
    };
    for &(i, n) in steps.iter().rev() {
        let end = i + n.max(1);
        let before = lazy.geometry_bytes();
        let bytes = (i..end).map(|j| m.size(j) as u64).sum::<u64>();
        if n == 0 {
            let prepared = pollster::block_on(Renderer::prepare_baked(i, file(i))).unwrap();
            lazy.upload_prepared(prepared).unwrap();
        }
        #[cfg(feature = "generated")]
        if n != 0 {
            lazy.generate_baked(i).unwrap();
            assert!(lazy.generate_baked(i).is_err());
        }
        assert!((i..end).all(|j| lazy.baked_resident(j)));
        assert_eq!(lazy.geometry_bytes(), before + bytes);
        if end == m.count() {
            assert!(lazy.finish_baked().is_err());
            assert!(lazy.upload_baked(i, &file(i)).is_err());
            assert_eq!(lazy.geometry_bytes(), before + bytes);
            for gpu in [&mut lazy, &mut strict] {
                gpu.replace_preset(patch).unwrap();
                gpu.replace_groom_regions(&patch.hair, &[]).unwrap();
                gpu.set_appearance(look);
                gpu.set_pose(crate::Pose::Walk(0.38));
            }
            lazy.draw(0., 0., 1., ALL).unwrap();
            assert!(lazy.read_rgba().unwrap() != exterior);
        }
        assert_eq!(lazy.pages.last().unwrap().bit, 0);
        assert!(
            lazy.pages
                .iter()
                .filter_map(|p| p.baked.as_ref())
                .map(|slice| (slice.chunk, slice.start))
                .is_sorted()
        );
    }
    assert_eq!(lazy.geometry_bytes(), strict.geometry_bytes());
    compare(&mut strict, &mut lazy, false);
    lazy.finish_baked().unwrap();
    assert!((0..m.count()).all(|i| lazy.baked_resident(i)));
    assert!(!lazy.baked_resident(m.count()));
    assert!(lazy.enable_lazy().is_err());
    let (rest, _) = presets.stage("", &[], &[]).unwrap();
    lazy.replace_preset(rest).unwrap();
    lazy.set_appearance(Default::default());
    lazy.set_pose(crate::Pose::Rest);
    let editable = (0..m.count()).fold(ALL, |mask, i| mask & !m.chunk_mask(i));
    lazy.draw(0., 0., 1., editable).unwrap();
    assert!(lazy.read_rgba().unwrap() == exterior);
}

// Reconstruct the original untrimmed u32 guide indices independently of
// the compact upload path, using two vertices for every guide point.
fn legacy_ribbons(gpu: &mut Renderer, body: &Assembly) {
    for page in gpu.pages.iter_mut().filter(|p| p.bit == HAIR) {
        let (region, start) = page.fibre.unwrap();
        let h = &body.hair[region];
        let count = (h.anchors.len() - start).min(crate::pages::fibres::CHUNK_GUIDES);
        let mut legacy = Vec::with_capacity(page.count as usize);
        for guide in 0..count {
            for i in 0..h.points - 1 {
                let v = ((guide * h.points + i) * 2) as u32;
                legacy.extend([v, v + 1, v + 2, v + 2, v + 1, v + 3]);
            }
        }
        assert_eq!(page.count as usize, legacy.len());
        assert_eq!(page.index.size(), legacy.len() as u64 * 2);
        assert_eq!(page.index_format, gpu::IndexFormat::Uint16);
        page.index = gpu
            .device
            .create_buffer_init(&gpu::util::BufferInitDescriptor {
                label: Some("Original guide indices"),
                usage: gpu::BufferUsages::INDEX,
                contents: bytemuck::cast_slice(&legacy),
            });
        page.index_format = gpu::IndexFormat::Uint32;
    }
}

#[test]
#[ignore = "requires private Blender captures, material samples and wgpu"]
fn baked_matches_cold_layers_masks_and_composition() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let dir = root.join(format!("static-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut pack = Vec::with_capacity(editable::SIZE);
    editable::bake(&load(&root, Lod::Viewport, None), &mut pack).unwrap();
    for lod in [Lod::Viewport, Lod::Full] {
        let cold = |body: &Assembly| {
            pollster::block_on(Renderer::native_with_lod(480, 800, body, lod)).unwrap()
        };
        let body = load(&root, lod, None);
        let start = Instant::now();
        bake_static(&body, lod, &dir).unwrap();
        println!("{lod:?} native preprocessing {:?}", start.elapsed());
        let json_path = dir.join(format!("{}.json", name(lod)));
        let raw = fs::read_to_string(&json_path).unwrap();
        let manifest = BakeManifest::parse(&raw, lod).unwrap();
        let bytes = manifest.inventory()["geometryBytes"].as_u64().unwrap();
        let count = manifest.count();
        let static_bytes: usize = (0..count).map(|i| manifest.size(i)).sum();
        assert!((0..count).all(|i| manifest.chunk_mask(i).count_ones() == 1));
        assert!(BakeManifest::parse(&raw[..raw.len() - 1], lod).is_err());
        let mut tampered: serde_json::Value = serde_json::from_str(&raw).unwrap();
        tampered["chunks"][0]["pages"][0]["vertices"] = serde_json::json!(65537);
        assert!(BakeManifest::parse(&tampered.to_string(), lod).is_err());
        let mut reference = cold(&body);
        legacy_ribbons(&mut reference, &body);
        drop(body);
        let sparse = editable::load(pack.as_slice()).unwrap();
        assert!(
            super::super::build_pages(&reference.device, &sparse, None, &reference.display)
                .is_err()
        );
        let mut presets = states::Presets::from_editable(sparse).unwrap();
        let (sparse, _) = presets.stage("", &[], &[]).unwrap();
        let start = Instant::now();
        let mut gpu =
            pollster::block_on(Renderer::native_baked(480, 800, sparse, manifest)).unwrap();
        assert!(gpu.draw(0., 0., 1., ALL).is_err());
        assert!(gpu.finish_baked().is_err());
        assert!(gpu.replace_preset(sparse).is_err());
        for i in 0..count {
            let bin = dir.join(format!("{}-{i:03}.bin", name(lod)));
            let mut data = fs::read(&bin).unwrap();
            if i == 0 {
                assert!(gpu.upload_baked(1, &data).is_err());
                data[0] ^= 1;
                assert!(gpu.upload_baked(i, &data).is_err());
                data[0] ^= 1;
            }
            gpu.upload_baked(i, &data).unwrap();
            assert!(gpu.upload_baked(i, &data).is_err());
            fs::remove_file(bin).unwrap();
        }
        fs::remove_file(json_path).unwrap();
        gpu.finish_baked().unwrap();
        assert!(gpu.finish_baked().is_err());
        println!(
            "{lod:?} {count} static files, {static_bytes} static bytes, {:?} native total upload, {} -> {} GPU bytes",
            start.elapsed(),
            reference.geometry_bytes(),
            gpu.geometry_bytes()
        );
        assert_baked_inventory(&gpu, bytes);
        assert!(gpu.geometry_bytes() < reference.geometry_bytes());
        let camera = crate::camera(0., 0., 6., 480. / 800., true, 1.6);
        let static_draws: Vec<_> = gpu.pages.iter().filter_map(|p| p.baked.as_ref()).collect();
        let culled = static_draws.iter().filter(|s| !s.visible(&camera)).count();
        println!(
            "{lod:?} head zoom skips {culled}/{} static draw calls",
            static_draws.len()
        );
        assert!(culled > 0);
        compare(&mut reference, &mut gpu, true);
        gpu.draw(0., 0., 1., ALL).unwrap();
        let rest = gpu.read_rgba().unwrap();
        let changes = fs::read(root.join("fat/32.bin")).unwrap();
        let (patch, _) = presets.stage("fat/32", &changes, &[]).unwrap();
        gpu.replace_preset(patch).unwrap();
        presets.release();
        let fat = load(&root, lod, Some("fat/32"));
        let mut reference = reference.with_pose(&fat, lod).unwrap();
        legacy_ribbons(&mut reference, &fat);
        compare(&mut reference, &mut gpu, false);
        let (patch, _) = presets.stage("", &[], &[]).unwrap();
        gpu.replace_preset(patch).unwrap();
        gpu.draw(0., 0., 1., ALL).unwrap();
        assert!(gpu.read_rgba().unwrap() == rest);
    }
    fs::remove_dir(&dir).unwrap();
}
