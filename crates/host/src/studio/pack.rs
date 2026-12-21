//! At most two compressed pages in flight, with a single expanded page
//! handed to the GPU at a time. No application-level cache of raw
//! assembly data, render surfaces or previously applied compositions.
use super::{dom::window, progress};
use crate::body::Body;
use futures_util::{
    future::try_join,
    stream::{self, Peekable, Stream, StreamExt},
};
use human_assembly::{beard, editable, states};
use human_body_render::{BakeManifest, Lod, Renderer};
use js_sys::Uint8Array;
use serde_json::Value;
use std::{
    future::poll_fn,
    pin::{Pin, pin},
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
    let size = states::state_bytes(key).ok_or("Unknown body composition")? as usize;
    let data = fetch(
        signal,
        &format!("{key}.bin"),
        size + human_capture_codec::OVERHEAD + states::RECIPE_MAGIC.len(),
    )
    .await?;
    let encoded = data.to_vec();
    drop(data);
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

pub(super) async fn open(
    signal: &AbortSignal,
    canvas: HtmlCanvasElement,
    detail: &str,
    key: &str,
) -> Result<(Body, Value), String> {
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
    let sizes: Vec<_> = (0..manifest.count()).map(|i| manifest.size(i)).collect();
    progress("Loading skin, body composition and hair", 0.1);
    let mut edit = binary(signal, "bake/edit.bin", editable::SIZE).await?;
    editable::restore(&mut edit)?;
    let body = editable::load_browser(&edit).await?;
    check(signal)?;
    let mut presets = states::Presets::from_editable(body)?;
    drop(edit);
    let (beard, delta) = try_join(
        binary(signal, "beard/guides.bin", beard::SIZE),
        changes(signal, key),
    )
    .await?;
    let (sparse, guides) = presets.stage_composition(key, delta, &beard)?;
    progress("Preparing the WebGPU viewport", 0.25);
    let total = sizes.iter().sum::<usize>();
    let mut uploaded = 0;
    let pages = stream::iter(sizes.into_iter().enumerate())
        .map(|(i, size)| async move {
            let path = format!("bake/{detail}-{i:03}.bin");
            let data = fetch(signal, &path, size + human_capture_codec::OVERHEAD).await;
            (i, size, data)
        })
        .buffered(2)
        .peekable();
    let mut pages = pin!(pages);
    let mut renderer = prefetch_during(
        pages.as_mut(),
        Renderer::web_baked(canvas, sparse, manifest),
    )
    .await?;
    presets.release();
    while let Some((i, size, encoded)) = pages.next().await {
        check(signal)?;
        let data = decode(encoded?, size)?;
        prefetch_during(pages.as_mut(), renderer.upload_baked(i, &data)).await?;
        check(signal)?;
        uploaded += size;
        progress(
            "Loading anatomical layers",
            0.3 + 0.68 * uploaded as f64 / total as f64,
        );
    }
    renderer.finish_baked()?;
    check(signal)?;
    Ok((Body::new(renderer, presets, beard, guides), inventory))
}
