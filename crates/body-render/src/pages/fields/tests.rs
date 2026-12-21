//! Private comparison with tools/assembly/extract_dynamic_normals.py.
//! HGP_BAKE_DIR may point to a trial bake with the same pinned manifest.
use super::{MESHES, POINTS, Shading, smooth, validate};
use crate::{BakeManifest, Lod, pages::vertex};
use human_assembly::states::Presets;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

#[test]
#[ignore = "requires the original assembly, 20 compositions, Blender normals and verified v2 bake"]
fn all_composition_normals_match_blender_snorm8() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let bake = std::env::var_os("HGP_BAKE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("studio/bake"));
    let manifest = fs::read_to_string(bake.join("full.json")).unwrap();
    let edits = BakeManifest::verified(&manifest, Lod::Full)
        .unwrap()
        .take_edits();
    validate(&edits).unwrap();

    let base = human_assembly::load_reader(
        &fs::read_to_string(root.join("assembly/manifest.json")).unwrap(),
        File::open(root.join("assembly/data.bin")).unwrap(),
    )
    .unwrap();
    let mut presets = Presets::capture(&base).unwrap();
    drop(base);
    let mut reference = File::open(root.join("fields-audit/dynamic.bin")).unwrap();
    let mut digest = Sha256::new();
    let mut tested = 0;
    let mut bytes = Vec::new();
    for percent in 12..=32 {
        let (key, state) = if percent == 12 {
            (String::new(), Vec::new())
        } else {
            let key = format!("fat/{percent}");
            let state = fs::read(root.join(format!("{key}.bin"))).unwrap();
            (key, state)
        };
        let (body, _) = presets.stage(&key, &state, &[]).unwrap();
        assert_eq!(body.state_key().unwrap_or_default(), key);
        let shading = Shading::for_state(body, &edits).unwrap();
        for (id, points) in MESHES.into_iter().zip(POINTS) {
            let mesh = &body.meshes[id];
            let codes = shading.for_mesh(id, mesh).unwrap().codes.unwrap();
            let normals = smooth(mesh, codes).unwrap();
            assert_eq!(normals.len(), points);
            bytes.resize(points * 12, 0);
            reference.read_exact(&mut bytes).unwrap();
            digest.update(&bytes);
            for (i, normal) in normals.into_iter().enumerate() {
                // Exercise the actual vertex packing path. Convert each Blender
                // component independently of the fitter and page packer.
                let word = vertex(mesh.vertices[i], normal, [0; 4], [0; 4])[3];
                let packed = word.to_ne_bytes();
                let expected: [i8; 3] = std::array::from_fn(|axis| {
                    let pos = i * 12 + axis * 4;
                    let v = f32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap());
                    (v * 127.).round() as i8
                });
                assert_eq!(
                    [packed[0] as i8, packed[1] as i8, packed[2] as i8],
                    expected,
                    "{percent}% mesh {id}, vertex {i}"
                );
            }
            tested += points;
        }
    }
    assert_eq!(tested, 21 * 407_459);
    assert_eq!(reference.read(&mut [0]).unwrap(), 0);
    assert_eq!(
        format!("{:x}", digest.finalize()),
        "964b37932517276ed2eefb30154f5da036d8981d51ee742d120e0dd54a7acb6d"
    );
}
