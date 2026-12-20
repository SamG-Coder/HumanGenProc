use super::*;

#[test]
#[ignore = "requires private Blender assembly"]
fn pinned_assembly() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/assembly");
    let m = std::fs::read_to_string(dir.join("manifest.json")).unwrap();
    let body = load_reader(&m, std::fs::File::open(dir.join("data.bin")).unwrap()).unwrap();
    assert_eq!(body.meshes.len(), 2164);
    assert_eq!(body.hair.len(), 22);
}

fn fixture() -> (Manifest, Vec<u8>) {
    let mut data = vec![];
    let xyz = [0., 0., 1000., 100., 0., 1000., 0., -50., 1000.];
    data.extend(xyz.into_iter().flat_map(f32::to_le_bytes));
    data.extend([0, 1, 2, 0, 0].into_iter().flat_map(u32::to_le_bytes));
    let offset = data.len();
    data.extend(
        [25., -25., 1000., 25., -25., 1005., 0.03, 0.01]
            .into_iter()
            .flat_map(f32::to_le_bytes),
    );
    data.extend([0, 1, 2].into_iter().flat_map(u32::to_le_bytes));
    data.extend([0.25, 0.25, 0.5].into_iter().flat_map(f32::to_le_bytes));
    let entry = MeshEntry {
        name: SKIN.into(),
        layer: "Skin".into(),
        vertices: 3,
        triangles: 1,
        polygons: 1,
        materials: vec![Some("Skin".into())],
        offset: 0,
    };
    let guide = HairEntry {
        name: "Region".into(),
        strands: 1,
        points: 2,
        offset,
    };
    (
        Manifest {
            version: 1,
            source_sha256: SOURCE.into(),
            mapping_sha256: MAPPING.into(),
            data_sha256: format!("{:x}", Sha256::digest(&data)),
            frame: 240,
            meshes: vec![entry],
            hair: vec![guide],
        },
        data,
    )
}

#[test]
fn streams_in_metres_preserving_topology() {
    let (manifest, bytes) = fixture();
    struct Fragmented<'a>(&'a [u8]);
    impl Read for Fragmented<'_> {
        fn read(&mut self, dst: &mut [u8]) -> std::io::Result<usize> {
            let n = dst.len().min(7);
            self.0.read(&mut dst[..n])
        }
    }
    let body = decode(manifest, Fragmented(&bytes)).unwrap();
    assert_eq!(body.meshes[0].vertices[2], [0., 1., 0.05]);
    assert_eq!(body.meshes[0].triangles[0], [0, 1, 2]);
    assert_eq!(body.hair[0].positions[0], [0.025, 1., 0.025]);
    assert_eq!(body.hair[0].radii[0], 0.03 / 1000.);
}

#[test]
fn reject_corrupt_inputs() {
    assert!(load("{}", &[]).is_err());
    let (mut manifest, bytes) = fixture();
    manifest.hair[0].offset += 1;
    assert!(decode(manifest, &bytes[..]).is_err());
    for end in [0, 15, 56, 57, 111] {
        let (manifest, bytes) = fixture();
        assert!(decode(manifest, &bytes[..end]).is_err());
    }
    let (manifest, mut bytes) = fixture();
    bytes.push(0);
    assert!(decode(manifest, &bytes[..]).is_err());
    let (manifest, mut bytes) = fixture();
    bytes[80] ^= 1;
    assert!(
        decode(manifest, &bytes[..])
            .unwrap_err()
            .contains("corrupt")
    );
}

#[test]
fn reject_geometry_before_returning_partial_state() {
    for (word, value, reason) in [
        (0, f32::INFINITY.to_bits(), "coordinates"),
        (9, 3, "Invalid triangle"),
        (12, 1, "Invalid triangle"),
        (13, 1, "Invalid triangle"),
        (14, 40_f32.to_bits(), "Detached root"),
        (20, (-1_f32).to_bits(), "radius"),
        (22, 1, "attachment"),
        (25, 0, "attachment"),
    ] {
        let (manifest, mut bytes) = fixture();
        bytes[word * 4..word * 4 + 4].copy_from_slice(&value.to_le_bytes());
        assert!(
            decode(manifest, &bytes[..]).unwrap_err().contains(reason),
            "{word}"
        );
    }
}
