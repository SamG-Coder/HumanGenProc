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
    init.set_cache(RequestCache::NoStore);
    init.set_redirect(RequestRedirect::Error);
    init.set_mode(RequestMode::SameOrigin);
    let headers = web_sys::Headers::new().map_err(|_| "Headers unavailable")?;
    headers
        .set("X-Assembly-Intent", "accepted")
        .map_err(|_| "Cannot set request headers")?;
    init.set_headers(&headers);
    let url = format!("./local/{name}");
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
        if length == 0 || length > max {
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
        if data.length() as usize != length {
            return Err(format!("Incomplete model stream ({name})."));
        }
        return Ok(data);
    }
    Err(format!("Could not read model stream ({name})."))
}

async fn binary(signal: &AbortSignal, name: &str, size: usize) -> Result<Vec<u8>, String> {
    let data = fetch(signal, name, size + human_capture_codec::OVERHEAD).await?;
    decode(data, size)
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
) -> Result<states::Composition, String> {
    check(signal)?;
    crate::design::fat_percent(key)?;
    if key.is_empty() {
        return Ok(states::Composition::Captured(Vec::new()));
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
) -> Result<(states::Presets, BeardSource, states::Composition), String> {
    let mut edit = binary(signal, "bake/edit.bin", editable::SIZE).await?;
    #[cfg(feature = "generated")]
    if editable::is_bare(&edit) {
        let mut body = editable::decode_bare_browser(&mut edit).await?;
        drop(edit);
        check(signal)?;
        let beard = BeardSource::generate(&mut body)?;
        let presets = states::Presets::from_editable(body)?;
        return Ok((presets, beard, changes(signal, key).await?));
    }
    editable::restore(&mut edit)?;
    let body = editable::load_browser(&edit).await?;
    drop(edit);
    check(signal)?;
    let presets = states::Presets::from_editable(body)?;
    let (beard, delta) = try_join(
        binary(signal, "beard/guides.bin", beard::SIZE),
        changes(signal, key),
    )
    .await?;
    Ok((presets, BeardSource::Captured(beard), delta))
}

// The pinned inventories use the same layer order at both detail levels.
pub(super) const ADIPOSE: u32 = 1 << 12;
const NEURAL: u32 = 1 << 17;
const OCULAR: u32 = 1 << 21;
pub(super) type Projection = Rc<dyn Fn([f32; 3]) -> [f32; 3]>;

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

    pub(super) async fn download(
        self,
        signal: &AbortSignal,
        detail: &str,
    ) -> Result<Uint8Array, String> {
        let path = match self.source {
            Source::Network(first) => format!("bake/{detail}-{first:03}.bin"),
            Source::Eyes => "bake/eyes.bin".into(),
            #[cfg(feature = "generated")]
            Source::Generated(_) => return Err("Generated layer entered the network queue".into()),
        };
        fetch(signal, &path, self.bytes + human_capture_codec::OVERHEAD).await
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
    let (mut presets, beard, delta) = editable_body(signal, key).await?;
    check(signal)?;
    let mut layers = Layers::new(mask, uploads(&manifest, &beard)?, projection.clone());
    let steps = layers.required();
    let (sparse, guides) = beard.stage(&mut presets, key, delta)?;
    progress("Preparing the WebGPU viewport", 0.25);
    let total = steps.iter().map(|step| step.bytes).sum::<usize>();
    let mut uploaded = 0;
    let network = steps.iter().filter(|step| step.network());
    let pages = stream::iter(network)
        .map(|step| step.download(signal, detail))
        .buffered(2)
        .peekable();
    let mut pages = pin!(pages);
    let mut renderer =
        prefetch_during(pages.as_mut(), Renderer::web_lazy(canvas, sparse, manifest)).await?;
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
    let mut body = Body::new(renderer, presets, beard, guides);
    body.set_adipose(mask & ADIPOSE != 0)?;
    Ok((body, inventory, layers))
}
