//! Compare rendered head coverage with and without each kind of groom.
//! Keep this separate from the compute probe: stale render bind groups can
//! drop all strands while the underlying skinning compute pass is correct.
use super::*;
use crate::Pose;
use std::{fs, path::Path};

const SKIN: u32 = 1 << 19;

fn portrait(renderer: &mut Renderer, mask: u32) -> Vec<u8> {
    renderer.draw_at(0., 0., 4.5, mask, 1.598).unwrap();
    renderer.read_rgba().unwrap()
}

fn changes(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(p, q)| (0..3).any(|c| p[c].abs_diff(q[c]) > 5))
        .count()
}

#[test]
#[ignore = "requires private Blender assembly, beard guides, walk table and WebGPU"]
fn groom_survives_walk_install_and_root_replacement() {
    let local = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let mut body = human_assembly::load_reader(
        &fs::read_to_string(local.join("assembly/manifest.json")).unwrap(),
        fs::File::open(local.join("assembly/data.bin")).unwrap(),
    )
    .unwrap();
    let mut renderer = pollster::block_on(Renderer::native(320, 320, &body)).unwrap();
    renderer.haircut(10, 511).unwrap();
    renderer
        .install_walk(&fs::read(local.join("skeleton-original/walk-muscles.bin")).unwrap())
        .unwrap();
    let banks = ["Cheeks", "Jaw and chin", "Upper lip"];
    let dormant = body.hair.clone();
    human_assembly::beard::activate(
        &mut body,
        &fs::read(local.join("beard/guides.bin")).unwrap(),
    )
    .unwrap();
    for pose in [
        Pose::Walk(0.),
        Pose::Walk(0.35),
        Pose::Walk(0.86),
        Pose::Idle(0.5),
        Pose::Look(0.25),
    ] {
        renderer.set_pose(pose);
        let bare = portrait(&mut renderer, SKIN);
        let hair = portrait(&mut renderer, SKIN | HAIR);
        renderer.haircut(0, 511).unwrap();
        let brows = portrait(&mut renderer, SKIN | HAIR);
        renderer.replace_groom_regions(&body.hair, &banks).unwrap();
        let beard = portrait(&mut renderer, SKIN | HAIR);
        let scalp_pixels = changes(&hair, &brows);
        let brow_pixels = changes(&brows, &bare);
        let beard_pixels = changes(&beard, &brows);
        println!("{pose:?} scalp {scalp_pixels} original groom {brow_pixels} beard {beard_pixels}");
        assert!(scalp_pixels > 1_000, "Lost generated scalp at {pose:?}");
        assert!(brow_pixels > 50, "Lost attached guides at {pose:?}");
        assert!(
            beard_pixels > 50,
            "Lost replacement beard guides at {pose:?}"
        );
        renderer.replace_groom_regions(&dormant, &banks).unwrap();
        renderer.haircut(10, 511).unwrap();
        let restored = portrait(&mut renderer, SKIN | HAIR);
        assert_eq!(0, changes(&hair, &restored));
    }
}
