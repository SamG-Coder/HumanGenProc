//! At most two compressed pages in flight, with a single expanded page
//! handed to the GPU at a time. No application-level cache of raw
//! assembly data, render surfaces or previously applied compositions.
use super::{dom::window, progress, stream::Layers};
use crate::{
    body::{BeardSource, Body},
    camera,
};
use futures_util::{
    future::try_join,
    stream::{self, Peekable, Stream, StreamExt},
};
use human_assembly::{beard, editable, states};
use human_body_render::{BakeManifest, Lod, PreparedBake, Renderer};
use js_sys::Uint8Array;
use serde_json::Value;
use std::{
    future::poll_fn,
    pin::{Pin, pin},
    rc::Rc,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    AbortSignal, HtmlCanvasElement, RequestCache, RequestInit, RequestMode, RequestRedirect,
    Response,
};

fn check(signal: &AbortSignal) -> Result<(), String> {
    if signal.aborted() {
        Err("Load cancelled".into())
    } else {
        Ok(())
    }
}

// Fail closed on redirects and malformed responses. Only network errors
// and explicitly transient HTTP responses should be retried.
async fn fetch(signal: &AbortSignal, name: &str, max: usize) -> Result<Uint8Array, String> {
    let init = RequestInit::new();
    init.set_signal(Some(signal));
    let public = cfg!(feature = "public-alpha");
    init.set_cache(if public {
        RequestCache::Default
    } else {
        RequestCache::NoStore
    });
    init.set_redirect(RequestRedirect::Error);
    init.set_mode(RequestMode::SameOrigin);
    #[cfg(feature = "public-alpha")]
    let url = format!("./assets/{name}");
    #[cfg(not(feature = "public-alpha"))]
    let url = {
        let headers = web_sys::Headers::new().map_err(|_| "Headers unavailable")?;
        headers
            .set("X-Assembly-Intent", "accepted")
            .map_err(|_| "Cannot set request headers")?;
        init.set_headers(&headers);
        format!("./local/{name}")
    };
    for _ in 0..3 {
        check(signal)?;
        let response = JsFuture::from(window().fetch_with_str_and_init(&url, &init)).await;
        let Ok(response) = response else { continue };
        let response: Response = response.unchecked_into();
        if matches!(response.status(), 408 | 502 | 503 | 504) {
            continue;
        }
        if response.status() != 200 {
            return Err(format!("Missing model data ({name})."));
        }
        let length = response
            .headers()
            .get("content-length")
            .ok()
            .flatten()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        // A static CDN can compress JSON or omit the transfer length.
        // Enforce the decoded ceiling as well as the stream's own digest.
        let encoded = public && response.headers().has("content-encoding").unwrap_or(false);
        if (!public && length == 0) || (!encoded && length > max) {
            return Err(format!("Invalid model stream size ({name})."));
        }
        let Ok(buffer) = JsFuture::from(
            response
                .array_buffer()
                .map_err(|_| "Cannot read model stream")?,
        )
        .await
        else {
            continue;
        };
        check(signal)?;
        let data = Uint8Array::new(&buffer);
        let n = data.length() as usize;
        if n == 0 || n > max || (!encoded && length != 0 && n != length) {
            return Err(format!("Incomplete model stream ({name})."));
        }
        return Ok(data);
    }
    Err(format!("Could not read model stream ({name})."))
}

#[cfg(feature = "exterior")]
pub(super) async fn walk(signal: &AbortSignal) -> Result<Vec<u8>, String> {
    let data = fetch(signal, "bake/walk.bin", 16 * 1024 * 1024).await?;
    Ok(data.to_vec())
}

async fn binary(signal: &AbortSignal, name: &str, size: usize) -> Result<Vec<u8>, String> {
    let data = fetch(signal, name, size + human_capture_codec::OVERHEAD).await?;
    decode(data, size)
}

pub(super) async fn leg_map(
    signal: &AbortSignal,
    angle: u8,
    percent: u8,
    fitted: bool,
) -> Result<human_body_render::leg_depth::Maps, String> {
    use human_body_render::leg_depth::{BYTES, Maps};
    use sha2::{Digest, Sha256};

    const PIN: &str = "d3a027046bcb41b057ec95f703cb6f4197e7058e2dfc1fc7ba8e14263273f104";
    const SIZE: usize = 4 * 21 * 32;
    if angle >= 4 || !(12..=32).contains(&percent) {
        return Err("Unknown leg measurement.".into());
    }
    let (prefix, pin) = if fitted {
        (
            "bake/fit-legs",
            "90b10d441c6edc4c0fc0a4eccf8aa67c7a6c1011cee2296df3fe52ef6278c4e2",
        )
    } else {
        ("bake/legs", PIN)
    };
    let index_path = format!("{prefix}.bin");
    let name = format!("{prefix}-{angle}-{percent}.bin");
    let (index, blob) = try_join(
        fetch(signal, &index_path, SIZE),
        fetch(signal, &name, 2 << 20),
    )
    .await?;
    let index = index.to_vec();
    if index.len() != SIZE || format!("{:x}", Sha256::digest(&index)) != pin {
        return Err("Unrecognised leg measurement index.".into());
    }
    let bytes = decode(blob, BYTES)?;
    let start = (usize::from(angle) * 21 + usize::from(percent - 12)) * 32;
    if Sha256::digest(&bytes)[..] != index[start..start + 32] {
        return Err("The projected layers failed verification.".into());
    }
    Maps::decode(&bytes)
}

fn decode(data: Uint8Array, size: usize) -> Result<Vec<u8>, String> {
    let encoded = data.to_vec();
    drop(data);
    human_capture_codec::decode(&encoded, size)
}

// A buffered stream only advances when polled. Drive header/body reads during
// WebGPU setup and each asynchronous digest. Peeking keeps the next compressed
// page in order and never makes the current task wait for a later download.
async fn prefetch_during<S: Stream, F: Future>(
    mut pages: Pin<&mut Peekable<S>>,
    task: F,
) -> F::Output {
    let mut task = pin!(task);
    poll_fn(|cx| {
        let _ = pages.as_mut().poll_peek(cx);
        task.as_mut().poll(cx)
    })
    .await
}

pub(super) async fn changes(
    signal: &AbortSignal,
    key: &str,
    mask: u32,
) -> Result<states::Composition, String> {
    check(signal)?;
    let percent = crate::design::fat_percent(key)?;
    if key.is_empty() {
        return Ok(states::Composition::Captured(Vec::new()));
    }
    if cfg!(feature = "exterior") && (mask & ADIPOSE == 0 || cfg!(feature = "public-alpha")) {
        let path = format!("bake/exterior-{percent}.bin");
        let skin = binary(signal, &path, states::EXTERIOR_RECIPE_BYTES);
        if mask & ADIPOSE == 0 {
            return skin.await.map(states::Composition::Exterior);
        }
        // Pages carries the split pair once. Reassemble in the original
        // recipe order so the existing full-surface digest still applies.
        let fat_path = format!("bake/adipose-{percent}.bin");
        let (mut fat, skin) = try_join(
            binary(signal, &fat_path, states::ADIPOSE_RECIPE_BYTES),
            skin,
        )
        .await?;
        fat.extend_from_slice(&skin);
        return Ok(states::Composition::Surface(fat));
    }
    let size = states::COMPOSITION_BYTES;
    let data = fetch(
        signal,
        &format!("{key}.bin"),
        size + human_capture_codec::OVERHEAD + states::RECIPE_MAGIC.len(),
    )
    .await?;
    let encoded = data.to_vec();
    drop(data);
    #[cfg(feature = "generated")]
    if let Some(payload) = encoded.strip_prefix(states::SURFACE_RECIPE_MAGIC) {
        return Ok(states::Composition::Surface(human_capture_codec::decode(
            payload,
            states::SURFACE_RECIPE_BYTES,
        )?));
    }
    if let Some(payload) = encoded.strip_prefix(states::RECIPE_MAGIC) {
        Ok(states::Composition::Generated(human_capture_codec::decode(
            payload, size,
        )?))
    } else {
        Ok(states::Composition::Captured(human_capture_codec::decode(
            &encoded, size,
        )?))
    }
}

async fn editable_body(
    signal: &AbortSignal,
    key: &str,
    mask: u32,
) -> Result<(states::Presets, BeardSource, states::Composition), String> {
    let exterior =
        cfg!(feature = "exterior") && (mask & ADIPOSE == 0 || cfg!(feature = "public-alpha"));
    let (path, bytes) = if exterior {
        ("bake/exterior.bin", editable::EXTERIOR_SIZE)
    } else {
        ("bake/edit.bin", editable::SIZE)
    };
    // Authenticate the rest model before requesting any composition.
    let mut edit = binary(signal, path, bytes).await?;
    #[cfg(feature = "generated")]
    if exterior || editable::is_bare(&edit) {
        let mut body = if exterior {
            editable::decode_exterior_browser(&mut edit).await?
        } else {
            editable::decode_bare_browser(&mut edit).await?
        };
        drop(edit);
        check(signal)?;
        let beard = BeardSource::generate(&mut body)?;
        let mut presets = states::Presets::from_editable(body)?;
        if exterior && mask & ADIPOSE != 0 {
            let rest = binary(signal, "bake/adipose.bin", editable::ADIPOSE_SIZE).await?;
            presets.restore_adipose("", Some(rest), Vec::new())?;
        }
        return Ok((presets, beard, changes(signal, key, mask).await?));
    }
    editable::restore(&mut edit)?;
    let body = editable::load_browser(&edit).await?;
    drop(edit);
    check(signal)?;
    let presets = states::Presets::from_editable(body)?;
    let (beard, delta) = try_join(
        binary(signal, "beard/guides.bin", beard::SIZE),
        changes(signal, key, mask),
    )
    .await?;
    Ok((presets, BeardSource::Captured(beard), delta))
}

// The pinned inventories use the same layer order at both detail levels.
pub(super) const ADIPOSE: u32 = 1 << 12;
const NEURAL: u32 = 1 << 17;
const OCULAR: u32 = 1 << 21;
pub(super) type Projection = Rc<dyn Fn([f32; 3]) -> [f32; 3]>;

/// The same bounded compressed read can serve overlapping layer selections.
/// The T02 rest template is independent of the active composition.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum File {
    Page(Upload),
    #[cfg(feature = "exterior")]
    Adipose,
    #[cfg(feature = "exterior")]
    Recipe(u32),
}

impl File {
    pub(super) fn needed(self, mask: u32) -> bool {
        match self {
            Self::Page(step) => step.needed(mask),
            #[cfg(feature = "exterior")]
            Self::Adipose | Self::Recipe(_) => mask & ADIPOSE != 0,
        }
    }

    pub(super) async fn download(
        self,
        signal: &AbortSignal,
        detail: &str,
    ) -> Result<Uint8Array, String> {
        let (path, size) = match self {
            Self::Page(step) => {
                let path = match step.source {
                    Source::Network(first) => {
                        // Resolve shared pages to one cache key. The static
                        // builder verifies this map against both manifests.
                        let (level, index) =
                            if cfg!(feature = "public-alpha") && detail == "viewport" {
                                match first {
                                    0..=15 => ("full", first),
                                    20 => ("full", 31),
                                    24..=27 => ("full", first + 12),
                                    _ => (detail, first),
                                }
                            } else {
                                (detail, first)
                            };
                        format!("bake/{level}-{index:03}.bin")
                    }
                    Source::Eyes => "bake/eyes.bin".into(),
                    #[cfg(feature = "generated")]
                    Source::Generated(_) => {
                        return Err("Generated layer entered the network queue".into());
                    }
                };
                (path, step.bytes)
            }
            #[cfg(feature = "exterior")]
            Self::Adipose => ("bake/adipose.bin".into(), editable::ADIPOSE_SIZE),
            #[cfg(feature = "exterior")]
            Self::Recipe(percent) => (
                format!("bake/adipose-{percent}.bin"),
                states::ADIPOSE_RECIPE_BYTES,
            ),
        };
        fetch(signal, &path, size + human_capture_codec::OVERHEAD).await
    }
}

#[cfg(feature = "exterior")]
pub(super) fn adipose(
    rest: Option<Uint8Array>,
    delta: Option<Uint8Array>,
) -> Result<(Option<Vec<u8>>, Vec<u8>), String> {
    let rest = rest
        .map(|raw| decode(raw, editable::ADIPOSE_SIZE))
        .transpose()?;
    let delta = match delta {
        Some(raw) => decode(raw, states::ADIPOSE_RECIPE_BYTES)?,
        None => Vec::new(),
    };
    Ok((rest, delta))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Network(usize),
    Eyes,
    #[cfg(feature = "generated")]
    Generated(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Upload {
    mask: u32,
    pub(super) bytes: usize,
    source: Source,
}

pub(super) enum Prepared {
    Baked(PreparedBake),
    Eyes(Vec<u8>),
    #[cfg(feature = "generated")]
    Generated(usize),
}

impl Prepared {
    pub(super) fn upload(self, renderer: &mut Renderer) -> Result<(), String> {
        match self {
            Self::Baked(file) => renderer.upload_prepared(file),
            Self::Eyes(data) => renderer.upload_eyes(&data),
            #[cfg(feature = "generated")]
            Self::Generated(first) => renderer.generate_baked(first),
        }
    }
}

impl Upload {
    pub(super) fn needed(self, mask: u32) -> bool {
        // The full neural layer already includes all globe meshes.
        self.mask & mask != 0 && (self.source != Source::Eyes || mask & NEURAL == 0)
    }

    pub(super) fn network(self) -> bool {
        matches!(self.source, Source::Network(_) | Source::Eyes)
    }

    pub(super) async fn prepare(
        self,
        encoded: Option<Uint8Array>,
        project: Option<human_capture_codec::Projection<'_>>,
    ) -> Result<Prepared, String> {
        match self.source {
            Source::Network(first) => {
                let encoded = encoded.ok_or("Missing static chunk")?;
                let bytes = encoded.to_vec();
                drop(encoded);
                let data = human_capture_codec::decode_with(&bytes, self.bytes, project)?;
                drop(bytes);
                Renderer::prepare_baked(first, data)
                    .await
                    .map(Prepared::Baked)
            }
            Source::Eyes => Ok(Prepared::Eyes(decode(
                encoded.ok_or("Missing ocular data")?,
                self.bytes,
            )?)),
            #[cfg(feature = "generated")]
            Source::Generated(first) => Ok(Prepared::Generated(first)),
        }
    }
}

// Collapse a generated layer into one synchronous operation. Count every
// replaced chunk for progress, but never put its path into the fetch queue.
fn uploads(manifest: &BakeManifest, beard: &BeardSource) -> Result<Vec<Upload>, String> {
    let mut steps = Vec::with_capacity(manifest.count() + 1);
    steps.push(Upload {
        mask: OCULAR,
        bytes: Renderer::EYES_BYTES,
        source: Source::Eyes,
    });
    let mut first = 0;
    while first < manifest.count() {
        let (count, source) = match beard {
            BeardSource::Captured(_) => (1, Source::Network(first)),
            #[cfg(feature = "generated")]
            BeardSource::Generated(_) => match manifest.generated_count(first) {
                0 => (1, Source::Network(first)),
                n => (n, Source::Generated(first)),
            },
        };
        if count > manifest.count() - first {
            return Err("Generated layer exceeds the verified manifest".into());
        }
        let bytes = (first..first + count).map(|i| manifest.size(i)).sum();
        steps.push(Upload {
            mask: manifest.chunk_mask(first),
            bytes,
            source,
        });
        first += count;
    }
    Ok(steps)
}

async fn skin_detail(
    signal: &AbortSignal,
    pin: Option<String>,
) -> Result<Option<human_body_render::SkinDetail>, String> {
    use sha2::{Digest, Sha256};
    let Some(pin) = pin else {
        return Ok(None);
    };
    let blob = fetch(signal, "bake/detail.bin", 9 << 20).await?.to_vec();
    if format!("{:x}", Sha256::digest(&blob)) != pin {
        return Err("Skin detail does not match this installation".into());
    }
    human_body_render::SkinDetail::compressed(&blob).map(Some)
}

pub(super) async fn open(
    signal: &AbortSignal,
    canvas: HtmlCanvasElement,
    detail: &str,
    key: &str,
    mask: Option<u32>,
) -> Result<(Body, Value, Layers), String> {
    let lod = match detail {
        "full" => Lod::Full,
        "viewport" => Lod::Viewport,
        _ => return Err("Unknown detail level".into()),
    };
    progress("Checking the model", 0.05);
    let raw = fetch(signal, &format!("bake/{detail}.json"), 512 * 1024)
        .await?
        .to_vec();
    let manifest = BakeManifest::verified(
        std::str::from_utf8(&raw).map_err(|_| "Invalid model metadata")?,
        lod,
    )?;
    let inventory = manifest.inventory();
    let mask = mask.unwrap_or(camera::Layers::from_inventory(&inventory)?.surface_mask);
    let projection = manifest
        .scalp()?
        .map(|field| Rc::new(move |p| field.map(p)) as Projection);
    progress("Loading skin, body composition and hair", 0.1);
    let ((mut presets, beard, delta), refinement) = try_join(
        editable_body(signal, key, mask),
        skin_detail(signal, canvas.get_attribute("data-skin-detail")),
    )
    .await?;
    check(signal)?;
    let mut layers = Layers::new(mask, uploads(&manifest, &beard)?, projection.clone());
    let steps = layers.required();
    let (sparse, guides) = beard.stage(&mut presets, key, delta)?;
    let layout = Body::layout(sparse)?;
    progress("Preparing the WebGPU viewport", 0.25);
    let total = steps.iter().map(|step| step.bytes).sum::<usize>();
    let mut uploaded = 0;
    let network = steps.iter().filter(|step| step.network());
    let pages = stream::iter(network)
        .map(|step| File::Page(*step).download(signal, detail))
        .buffered(2)
        .peekable();
    let mut pages = pin!(pages);
    let mut renderer = prefetch_during(
        pages.as_mut(),
        Renderer::web_lazy(canvas, sparse, manifest, refinement),
    )
    .await?;
    renderer.enable_lazy()?;
    presets.commit_surfaces();
    for step in &steps {
        check(signal)?;
        let data = if step.network() {
            Some(pages.next().await.ok_or("Missing static chunk")??)
        } else {
            None
        };
        check(signal)?;
        let prepared =
            prefetch_during(pages.as_mut(), step.prepare(data, projection.as_deref())).await?;
        check(signal)?;
        layers.upload(&mut renderer, *step, prepared)?;
        uploaded += step.bytes;
        progress(
            "Loading visible layers",
            0.3 + 0.68 * uploaded as f64 / total as f64,
        );
    }
    check(signal)?;
    let mut body = Body::new(renderer, presets, beard, guides, layout);
    body.set_adipose(mask & ADIPOSE != 0)?;
    Ok((body, inventory, layers))
}
