//! Private bake step. Reuse the renderer so that the transfer order cannot
//! diverge from the original garment at either composition endpoint.
use crate::pages::{Batch, privacy_bounds, shorts};
use human_assembly::{Assembly, states};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

#[test]
#[ignore = "requires the pinned private assembly and writes its local walk attachment"]
fn capture_walk_attachment() {
    let local = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let mut body = human_assembly::load_reader(
        &fs::read_to_string(local.join("assembly/manifest.json")).unwrap(),
        fs::File::open(local.join("assembly/data.bin")).unwrap(),
    )
    .unwrap();
    let target = local.join("walk-attachment");
    fs::create_dir_all(&target).unwrap();
    capture(&body, &target.join("cloth.bin"));
    states::apply(
        &mut body,
        "fat/32",
        &fs::read(local.join("fat/32.bin")).unwrap(),
    )
    .unwrap();
    capture(&body, &target.join("cloth32.bin"));
}

fn capture(body: &Assembly, path: &Path) {
    let [lo, hi] = privacy_bounds(body).unwrap();
    let mut batch = Batch::default();
    shorts::build(&mut batch, body, lo, hi).unwrap();
    assert_eq!(batch.vertices.len(), 12_484);
    assert_eq!(batch.indices.len(), 24_960 * 3);
    let indices: &[u8] = bytemuck::cast_slice(&batch.indices);
    assert_eq!(
        format!("{:x}", Sha256::digest(indices)),
        "2ac410256b288151a3c0448177a4d020edf23811003b6d1525ca054cb78c8d0d"
    );
    fs::write(path.with_extension("indices"), indices).unwrap();
    fs::write(path, bytemuck::cast_slice(&batch.vertices)).unwrap();
}
