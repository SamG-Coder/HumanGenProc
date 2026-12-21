//! Build the same public Full exterior as the Studio, without a web server.
//! The source folder is the assets/bake directory of the verified alpha.
use crate::{
    body::{BeardSource, Body, studio_height},
    design::Settings,
    english,
};
use human_assembly::{
    editable,
    states::{self, Composition, Presets},
};
use human_body_render::{BakeManifest, Lod, Renderer, SkinDetail};
use human_capture_codec::{decode, decode_with};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::Path,
};

const DETAIL: &str = "32b7cd840f280e33896df49e3dceb25bc6f7e692d7324c21bc9b4e6b4869631a";

fn read(path: &Path, max: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(max as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() > max {
        return Err(format!("Oversize input {}", path.display()));
    }
    Ok(bytes)
}

pub fn write_english(
    bake: &Path,
    preset: usize,
    short_cover: bool,
    out: &mut impl Write,
) -> Result<(), String> {
    let index = preset
        .checked_sub(1)
        .filter(|&i| i < english::SEEDS.len())
        .ok_or("Expected an English preset from 1 to 10")?;
    let (look, recipe) = english::design(index);
    let seed = english::SEEDS[index];
    let key = human_life::fat::sample(f64::from(recipe.fat_percent))?.key;
    let binary = |name: &str, size: usize| {
        decode(
            &read(&bake.join(name), size + human_capture_codec::OVERHEAD)?,
            size,
        )
    };
    let raw = read(&bake.join("full.json"), 512 * 1024)?;
    let manifest = BakeManifest::verified(
        std::str::from_utf8(&raw).map_err(|e| e.to_string())?,
        Lod::Full,
    )?;
    let registered = read(&bake.join("detail.bin"), 9 << 20)?;
    if format!("{:x}", Sha256::digest(&registered)) != DETAIL {
        return Err("Unexpected registered detail archive".into());
    }
    let detail = SkinDetail::compressed(&registered)?;
    let scalp = manifest.scalp()?;
    let projection = |p| scalp.as_ref().map_or(p, |field| field.map(p));
    let pages: Vec<_> = (0..manifest.count())
        .filter(|&i| manifest.chunk_mask(i) & (3 << 21) != 0)
        .map(|i| (i, manifest.size(i)))
        .collect();
    let mut rest =
        editable::decode_exterior(&mut binary("exterior.bin", editable::EXTERIOR_SIZE)?)?;
    let beard = BeardSource::generate(&mut rest)?;
    let mut presets = Presets::from_editable(rest)?;
    let changes = if key.is_empty() {
        Composition::Captured(Vec::new())
    } else {
        Composition::Exterior(binary(
            &format!("exterior-{}.bin", recipe.fat_percent),
            states::EXTERIOR_RECIPE_BYTES,
        )?)
    };
    let (sparse, guides) = beard.stage(&mut presets, key, changes)?;
    let layout = Body::layout(sparse)?;
    let mut renderer = pollster::block_on(Renderer::native_exterior(sparse, manifest, detail))?;
    renderer.enable_lazy()?;
    renderer.upload_eyes(&binary("eyes.bin", Renderer::EYES_BYTES)?)?;
    for (i, size) in pages {
        let bytes = read(
            &bake.join(format!("full-{i:03}.bin")),
            size + human_capture_codec::OVERHEAD,
        )?;
        let data = decode_with(&bytes, size, Some(&projection))?;
        renderer.upload_baked(i, &data)?;
    }
    let mut body = Body::new(renderer, presets, guides, layout);
    body.set_adipose(false)?;
    let settings = Settings::new(Some(&recipe), key, body.beard_max())?;
    body.groom(&settings.groom)?;
    let renderer = &mut body.renderer;
    renderer.haircut_profile(look.haircut, seed, look.scalp_profile)?;
    renderer.set_appearance(look.appearance(seed));
    renderer.thigh_registration = true;
    renderer.write_exterior(
        out,
        seed,
        studio_height(settings.height_cm)?.delta_m,
        settings.composition(),
        short_cover,
    )
}

#[test]
fn refuses_invalid_selector_before_loading_assets() {
    for preset in [0, 11, usize::MAX] {
        let mut bytes = vec![];
        assert!(
            write_english(Path::new("."), preset, false, &mut bytes)
                .unwrap_err()
                .contains("preset")
        );
        assert!(bytes.is_empty());
    }
}
