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
            r.draw_scaled(yaw, pitch, zoom, mask, focus, pan, scale)
                .unwrap();
            r.read_rgba().unwrap()
        };
        let a = draw(cold);
        let b = draw(baked);
        let different = a.iter().zip(&b).filter(|(x, y)| x != y).count();
        assert_eq!(different, 0, "mask {mask:#x}, zoom {zoom}");
    }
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
        assert_eq!(gpu.geometry_bytes(), bytes);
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
