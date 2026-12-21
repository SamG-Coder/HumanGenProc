use super::*;
use crate::states::{self, Presets};
use std::fs::{File, read, read_to_string};
use std::time::{Duration, Instant};

#[test]
fn rejects_unknown_and_truncated_packs() {
    assert!(encode_recipe(&mut [0; 20]).is_err());
    assert!(restore(&mut [0; 20]).is_err());
    assert!(load(&b"xxxxxxxx"[..]).is_err());
    assert!(load(MAGIC.as_slice()).is_err());
    let mut fake = MAGIC.to_vec();
    fake.resize(MAGIC.len() + INVENTORY, b'9');
    assert!(load(fake.as_slice()).is_err());
}

#[test]
fn driver_corrections_are_versioned() {
    assert!(!has_driver_corrections(b"HGPEDR01").unwrap());
    assert!(has_driver_corrections(b"HGPEDR02").unwrap());
    assert!(has_driver_corrections(b"HGPEDR03").unwrap());
    assert!(has_driver_corrections(b"HGPEDR04").is_err());
    assert!(has_driver_corrections(MAGIC).is_err());
}

fn same_guide_banks(a: &[Hair], b: &[Hair]) {
    assert_eq!(a.len(), 22);
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(b) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.points, b.points);
        assert!(a.anchors == b.anchors);
        assert!(cast_slice::<_, u8>(&a.positions) == cast_slice::<_, u8>(&b.positions));
        assert!(cast_slice::<_, u8>(&a.radii) == cast_slice::<_, u8>(&b.radii));
        assert!(cast_slice::<_, u8>(&a.weights) == cast_slice::<_, u8>(&b.weights));
    }
}

fn same_editable_geometry(sparse: &Assembly, full: &Assembly) {
    assert!(is_sparse(sparse));
    assert_eq!(sparse.state_key(), full.state_key());
    assert_eq!(sparse.meshes.len(), full.meshes.len());
    for (id, (m, source)) in sparse.meshes.iter().zip(&full.meshes).enumerate() {
        assert_eq!(m.name, source.name);
        assert_eq!(m.layer, source.layer);
        assert_eq!(m.original_slots, source.original_slots);
        assert_eq!(m.original_vertices, source.original_vertices);
        assert_eq!(m.original_triangles, source.original_triangles);
        assert!(m.normals.is_empty());
        if PRESET_IDS.contains(&id) {
            assert_eq!(m.materials, source.materials);
            assert!(cast_slice::<_, u8>(&m.vertices) == cast_slice::<_, u8>(&source.vertices));
            assert!(m.triangles == source.triangles);
            assert!(m.polygon_indices == source.polygon_indices);
            assert!(m.material_slots == source.material_slots);
        } else {
            assert!(m.vertices.is_empty() && m.triangles.is_empty());
            assert!(m.polygon_indices.is_empty() && m.material_slots.is_empty());
        }
    }
    same_guide_banks(&sparse.hair, &full.hair);
}

fn same_samples(sparse: &Assembly, full: &Assembly) {
    assert!(sparse.skin_attributes == full.skin_attributes);
    let full_samples = full.tissue_attributes.as_deref().unwrap();
    let mut compact = sparse.tissue_attributes.as_deref().unwrap();
    let mut start = 0;
    for (id, m) in full.meshes.iter().enumerate() {
        let bytes = 3 * m.original_vertices * m.original_slots;
        if PRESET_IDS.contains(&id) {
            assert!(compact[..bytes] == full_samples[start..start + bytes]);
            compact = &compact[bytes..];
        }
        start += bytes;
    }
    assert!(compact.is_empty());
    assert_eq!(start, full_samples.len());
}

#[test]
#[ignore = "requires private assembly, sampled materials, state captures and beard banks"]
fn editable_matches_full_assembly() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let m = read_to_string(dir.join("assembly/manifest.json")).unwrap();
    let start = Instant::now();
    let fresh =
        || crate::load_reader(&m, File::open(dir.join("assembly/data.bin")).unwrap()).unwrap();
    let mut source = fresh();
    source.skin_attributes = Some(read(dir.join("skin/attributes.bin")).unwrap().into());
    source.tissue_attributes = Some(read(dir.join("tissue/attributes.bin")).unwrap());
    println!("source + samples {:?}", start.elapsed());
    let start = Instant::now();
    let mut packed = Vec::with_capacity(SIZE);
    bake(&source, &mut packed).unwrap();
    assert_eq!(packed.len(), SIZE);
    println!("editable bake {}, {:?}", packed.len(), start.elapsed());
    let fields = layout(&source);
    assert_eq!(fields.len(), (PRESET_IDS.len() + 19) * 4);
    let mut next = MAGIC.len() + INVENTORY;
    for (i, &(offset, bytes, triple)) in fields.iter().enumerate() {
        assert_eq!(offset, next);
        assert!(bytes > 0);
        assert_eq!(bytes % if triple { 12 } else { 4 }, 0);
        assert_eq!(
            triple,
            i % 4 == 0 || (i >= PRESET_IDS.len() * 4 && i % 4 == 3)
        );
        next += bytes;
    }
    assert_eq!(next + SKIN_BYTES + TISSUE_BYTES, SIZE);
    let spans = recipe_layout(&source);
    assert_eq!(spans.len(), fields.len() + 2);
    assert_eq!(
        spans
            .iter()
            .filter(|(_, _, k)| *k == RecipeField::Correction)
            .count(),
        42
    );
    let original = packed.clone();
    let mut controls = skin_controls(&source).unwrap();
    {
        let plain = fresh();
        let mut rebuilt = Vec::with_capacity(SIZE);
        bake_with_controls(&plain, &controls, &mut rebuilt).unwrap();
        assert!(rebuilt == original);
        controls[31] ^= 1;
        assert!(bake_with_controls(&plain, &controls, std::io::sink()).is_err());
        assert!(bake_with_controls(&plain, &[], std::io::sink()).is_err());
    }
    restore(&mut packed).unwrap();
    assert!(packed == original);
    // Rebuild the previous wire representation independently. Its pinned
    // digest came from the old baker, before the signed control corrections.
    generate::transform(&mut packed, true).unwrap();
    texture::transform(&mut packed, true).unwrap();
    packed[..8].copy_from_slice(LEGACY_RECIPE);
    assert_eq!(
        format!("{:x}", Sha256::digest(&packed)),
        "f5c79275d12316c0cff43138b7ab0a33637a645fdd793fd4b7751bd8a7dfee87"
    );
    restore(&mut packed).unwrap();
    assert!(packed == original);
    generate::transform(&mut packed, true).unwrap();
    texture::transform(&mut packed, true).unwrap();
    transform_drivers(&mut packed, true).unwrap();
    packed[..8].copy_from_slice(DRIVER_RECIPE);
    assert_eq!(
        format!("{:x}", Sha256::digest(&packed)),
        "436f3e588c3ef20af4b6cb1d80b9af8ae8847715fe0570c47ef2373a7294ac54"
    );
    restore(&mut packed).unwrap();
    assert!(packed == original);
    let start = Instant::now();
    encode_recipe(&mut packed).unwrap();
    println!("recipe bake {:?}", start.elapsed());
    assert!(packed.starts_with(RECIPE));
    // A symmetric encoder/decoder change can still break previously baked
    // packs. Pin the predictor's wire output separately from the source.
    assert_eq!(
        format!("{:x}", Sha256::digest(&packed)),
        "b2fb52c9439f24a1b8f66c5056a61cf1e04745c501b427ef3e1ed8633092fad1"
    );
    assert!(
        packed[texture::START + 2 * texture::TRIPLES..]
            .iter()
            .all(|&x| x == 0)
    );
    {
        let mut damaged = packed.clone();
        damaged[SIZE - 1] = 1;
        assert!(restore(&mut damaged).is_err());
    }
    let start = Instant::now();
    restore(&mut packed).unwrap();
    println!("recipe restore {:?}", start.elapsed());
    assert!(packed == original);
    drop(original);
    let start = Instant::now();
    let sparse = load(packed.as_slice()).unwrap();
    println!("editable load {:?}", start.elapsed());
    assert_eq!(layout(&sparse), fields);
    same_editable_geometry(&sparse, &source);
    same_samples(&sparse, &source);
    assert!(bake(&sparse, std::io::sink()).is_err());
    for id in [MAGIC.len(), MAGIC.len() + INVENTORY, SIZE / 2, SIZE - 1] {
        packed[id] ^= 1;
        assert!(load(packed.as_slice()).is_err());
        packed[id] ^= 1;
    }
    assert!(load(&packed[..SIZE - 1]).is_err());
    assert!(load(packed.as_slice().chain([0u8].as_slice())).is_err());
    let beard = read(dir.join("beard/guides.bin")).unwrap();
    {
        let mut copy = load(packed.as_slice()).unwrap();
        let mut presets = Presets::capture(&copy).unwrap();
        presets.take_samples(&mut copy);
        let (patch, _) = presets
            .stage("fat/18", &read(dir.join("fat/18.bin")).unwrap(), &[])
            .unwrap();
        same_samples(patch, &source);
        assert!(is_sparse(patch));
        let (rest, _) = presets.stage("", &[], &[]).unwrap();
        same_editable_geometry(rest, &source);
    }
    drop(packed);
    let rest_vertices = sparse.meshes[PRESET_IDS[0]].vertices.as_ptr();
    let rest_guides = sparse.hair[0].positions.as_ptr();
    let mut presets = Presets::from_editable(sparse).unwrap();
    let mut times = vec![];
    for percent in 12..=32 {
        let mut cold = fresh();
        let (key, bytes) = if percent == 12 {
            (String::new(), Vec::new())
        } else {
            let key = format!("fat/{percent}");
            let bytes = read(dir.join(format!("{key}.bin"))).unwrap();
            states::apply(&mut cold, &key, &bytes).unwrap();
            (key, bytes)
        };
        let start = Instant::now();
        let (patch, guides) = presets.stage(&key, &bytes, &beard).unwrap();
        times.push(start.elapsed());
        same_editable_geometry(patch, &cold);
        same_samples(patch, &source);
        crate::beard::activate(&mut cold, &beard).unwrap();
        same_guide_banks(&guides, &cold.hair);
        presets.release();
    }
    let mut bad = read(dir.join("fat/19.bin")).unwrap();
    assert!(presets.stage("fat/19", &bad, &beard[..1]).is_err());
    bad[100] ^= 1;
    assert!(presets.stage("fat/19", &bad, &beard).is_err());
    let (rest, _) = presets.stage("", &[], &[]).unwrap();
    assert_eq!(rest_vertices, rest.meshes[PRESET_IDS[0]].vertices.as_ptr());
    assert_eq!(rest_guides, rest.hair[0].positions.as_ptr());
    same_editable_geometry(rest, &source);
    times.sort();
    println!(
        "21 compositions with beard, median {:?}, max {:?}, total {:?}",
        times[10],
        times[20],
        times.iter().sum::<Duration>()
    );
}
