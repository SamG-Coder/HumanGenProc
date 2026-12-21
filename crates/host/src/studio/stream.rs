//! Only the unlocked editor owns a queue. A replacement selection may reuse
//! overlapping reads, but only its own ticket can publish a complete view.
use super::{
    Editor, camera,
    dom::{el, text, window},
    pack::{ADIPOSE, File, Prepared, Projection, Upload},
    with_editor,
};
use crate::camera::{AVAILABLE, View};
use futures_util::future::{FutureExt, LocalBoxFuture, Shared};
use human_body_render::{Renderer, jaw::TEETH};
const SKIN: u32 = 1 << 19;
use js_sys::{Promise, Uint8Array};
use std::{future::poll_fn, pin::pin};
use wasm_bindgen::UnwrapThrowExt;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{AbortController, AbortSignal};

type Download = Shared<LocalBoxFuture<'static, Result<Uint8Array, String>>>;

struct Flight {
    file: File,
    controller: AbortController,
    data: Download,
}

impl Drop for Flight {
    fn drop(&mut self) {
        if self.data.peek().is_none() {
            self.controller.abort();
        }
    }
}

pub(super) struct Layers {
    mask: u32,
    missing: Vec<Upload>,
    projection: Option<Projection>,
    flights: Vec<Flight>,
    active: Option<AbortController>,
    closing: bool,
}

impl Drop for Layers {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Layers {
    pub(super) fn new(mask: u32, missing: Vec<Upload>, projection: Option<Projection>) -> Self {
        Self {
            mask,
            missing,
            projection,
            flights: Vec::new(),
            active: None,
            closing: false,
        }
    }

    pub(super) fn mask(&self) -> u32 {
        self.mask
    }

    pub(super) fn required(&self) -> Vec<Upload> {
        self.missing
            .iter()
            .copied()
            .filter(|s| s.needed(self.mask))
            .collect()
    }

    pub(super) fn upload(
        &mut self,
        renderer: &mut Renderer,
        step: Upload,
        data: Prepared,
    ) -> Result<(), String> {
        data.upload(renderer)?;
        self.flights.retain(|f| f.file != File::Page(step));
        self.missing.retain(|s| *s != step);
        // Keep the manifest while the optional eye subset is outstanding,
        // even when the full T07 layer was requested first.
        if self.missing.is_empty() {
            renderer.finish_baked()?;
            self.projection = None;
        }
        Ok(())
    }

    fn cancel(&mut self) {
        if let Some(request) = self.active.take() {
            request.abort();
        }
    }

    #[cfg(feature = "exterior")]
    pub(super) fn composition_changed(&mut self, key: &str) {
        // The rest template remains useful across changes. A stale delta can
        // be dropped immediately, even while the connection is stalled.
        let percent = crate::design::fat_percent(key).ok();
        self.flights
            .retain(|f| !matches!(f.file, File::Recipe(p) if Some(p) != percent));
    }

    fn download(&mut self, file: File, detail: &str) -> Download {
        if let Some(existing) = self.flights.iter().find(|f| f.file == file) {
            return existing.data.clone();
        }
        let controller = AbortController::new().unwrap_throw();
        let signal = controller.signal();
        let detail = detail.to_owned();
        let data = async move { file.download(&signal, &detail).await }
            .boxed_local()
            .shared();
        self.flights.push(Flight {
            file,
            controller,
            data: data.clone(),
        });
        data
    }
}

fn status(busy: bool, label: &str) {
    if busy {
        el("layerPanel")
            .set_attribute("aria-busy", "true")
            .unwrap_throw();
    } else {
        el("layerPanel")
            .remove_attribute("aria-busy")
            .unwrap_throw();
    }
    text("layerStatus", label);
}

/// A detail switch reloads the currently displayed mask. A pending selection
/// may belong to a different manifest, so no request may outlive its device.
pub(super) fn opening_mask() -> Option<u32> {
    status(false, "");
    with_editor(|e| {
        e.stream.closing = true;
        e.stream.cancel();
        e.stream.flights.clear();
        e.view.mask
    })
    .or_else(|| (window().location().hash().as_deref() == Ok("#assembly")).then_some(AVAILABLE))
}

struct Request {
    signal: AbortSignal,
    steps: Vec<Upload>,
    projection: Option<Projection>,
}

impl Request {
    fn begin(mask: u32) -> Option<Self> {
        with_editor(|e| {
            let layers = &mut e.stream;
            if layers.closing || mask == 0 || mask & !AVAILABLE != 0 {
                return None;
            }
            layers.cancel();
            layers.mask = mask;
            let controller = AbortController::new().unwrap_throw();
            let signal = controller.signal();
            layers.active = Some(controller);
            // Keep the selected mask intact. Dentition is a dependency of
            // an open mouth in Exterior, not a change to the user's layers.
            let effective = if e.playback.uses_teeth() && mask & SKIN != 0 {
                mask | TEETH
            } else {
                mask
            };
            layers.flights.retain(|f| f.file.needed(effective));
            let mut steps: Vec<_> = layers
                .missing
                .iter()
                .copied()
                .filter(|s| s.needed(effective))
                .collect();
            // Drain reused transfers first to maintain the two-read limit.
            if !layers.flights.is_empty() {
                steps.sort_by_key(|s| !layers.flights.iter().any(|f| f.file == File::Page(*s)));
            }
            camera::checks(mask);
            let busy = !steps.is_empty();
            #[cfg(feature = "exterior")]
            let busy = busy || (mask & ADIPOSE != 0 && !e.body.adipose_ready());
            if busy {
                status(true, "Loading layers…");
            } else {
                status(false, "");
            }
            Some(Self {
                signal,
                steps,
                projection: layers.projection.clone(),
            })
        })
        .flatten()
    }

    /// Drive one following compressed read even while the current body or
    /// digest is pending. No editor borrow spans a fetch, decode or hash.
    async fn prepare(&self, step: Upload, rest: &[Upload]) -> Result<Prepared, String> {
        let (current, mut next) = with_editor(|e| {
            let mut get = |s| e.stream.download(File::Page(s), &e.detail);
            (
                step.network().then(|| get(step)),
                rest.iter().copied().find(|s| s.network()).map(get),
            )
        })
        .ok_or("Studio locked")?;
        let mut work = pin!(async {
            let encoded = match current {
                Some(bytes) => Some(bytes.await?),
                None => None,
            };
            if self.signal.aborted() {
                return Err("Load cancelled".into());
            }
            step.prepare(encoded, self.projection.as_deref()).await
        });
        poll_fn(|cx| {
            let result = work.as_mut().poll(cx);
            if let Some(data) = next.as_mut()
                && std::pin::Pin::new(data).poll(cx).is_ready()
            {
                next = None;
            }
            result
        })
        .await
    }

    fn check(&self, revoked: &impl Fn() -> bool) -> Result<(), String> {
        if revoked() || self.signal.aborted() {
            return Err("Load cancelled".into());
        }
        Ok(())
    }

    #[cfg(feature = "exterior")]
    async fn adipose(&self, revoked: &impl Fn() -> bool) -> Result<(), String> {
        async fn read(data: Option<Download>) -> Result<Option<Uint8Array>, String> {
            match data {
                Some(bytes) => bytes.await.map(Some),
                None => Ok(None),
            }
        }

        loop {
            self.check(revoked)?;
            let pending = with_editor(|e| {
                if e.stream.mask & ADIPOSE == 0 || e.body.adipose_ready() {
                    return Ok(None);
                }
                let percent = crate::design::fat_percent(&e.key)?;
                let rest = (!e.body.adipose_rest_ready())
                    .then(|| e.stream.download(File::Adipose, &e.detail));
                let delta = (!e.key.is_empty())
                    .then(|| e.stream.download(File::Recipe(percent), &e.detail));
                Ok::<_, String>(Some((e.key.clone(), rest, delta)))
            })
            .ok_or("Studio locked")??;
            let Some((key, rest, delta)) = pending else {
                return Ok(());
            };
            text("layerStatus", "Loading adipose…");
            let loaded = futures_util::future::try_join(read(rest), read(delta)).await;
            self.check(revoked)?;
            // A hidden edit cancels the previous recipe. Ignore that result
            // and reuse the same rest read with the latest committed shape.
            if with_editor(|e| e.key != key) == Some(true) {
                continue;
            }
            let (rest, delta) = loaded?;
            let (rest, delta) = super::pack::adipose(rest, delta)?;
            self.check(revoked)?;
            let restored = with_editor(|e| {
                if e.key != key {
                    return Ok(false);
                }
                e.body.restore_adipose(&key, rest, delta)?;
                e.stream.flights.retain(|f| matches!(f.file, File::Page(_)));
                Ok::<_, String>(true)
            })
            .ok_or("Studio locked")??;
            if restored {
                return Ok(());
            }
        }
    }

    async fn load(&self, revoked: &impl Fn() -> bool) -> Result<(), String> {
        #[cfg(feature = "exterior")]
        if !self.steps.is_empty()
            && with_editor(|e| {
                e.stream
                    .flights
                    .iter()
                    .any(|f| !matches!(f.file, File::Page(_)))
            }) == Some(true)
        {
            // Drain a shared adipose transfer before scheduling more pages.
            self.adipose(revoked).await?;
        }
        for (i, &step) in self.steps.iter().enumerate() {
            self.check(revoked)?;
            let remaining = &self.steps[i + 1..];
            let data = self.prepare(step, remaining).await?;
            self.check(revoked)?;
            with_editor(|e| e.stream.upload(&mut e.body.renderer, step, data))
                .ok_or("Studio locked")??;
            if !remaining.is_empty() {
                text(
                    "layerStatus",
                    &format!("Loading layers… {} / {}", i + 1, self.steps.len()),
                );
                // Several adjacent generators may be entirely synchronous.
                // Allow the next pointer, paint or cancellation event through.
                let _ = JsFuture::from(Promise::new(&mut |resolve, reject| {
                    if let Err(err) =
                        window().set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 0)
                    {
                        let _ = reject.call1(&wasm_bindgen::JsValue::NULL, &err);
                    }
                }))
                .await;
            }
        }
        // Recheck just before committing, as a composition can change during
        // any of the preceding asynchronous page reads.
        #[cfg(feature = "exterior")]
        self.adipose(revoked).await?;
        Ok(())
    }

    async fn run(self, view: Option<View>, revoked: impl Fn() -> bool) -> bool {
        let result = self.load(&revoked).await;
        let cancelled = revoked();
        if self.signal.aborted() {
            return false;
        }
        with_editor(|e| {
            e.stream.active.take();
            e.stream.flights.clear();
            let result = if cancelled {
                Err(String::new())
            } else {
                result.and_then(|()| commit(e, view))
            };
            let message = match &result {
                Err(error) if !cancelled => {
                    format!("Layers unchanged. {error} Select again to retry.")
                }
                _ => String::new(),
            };
            e.stream.mask = e.view.mask;
            camera::checks(e.view.mask);
            status(false, &message);
            el("studio")
                .dataset()
                .set("gpuBytes", &e.body.geometry_bytes().to_string())
                .unwrap_throw();
            result.is_ok()
        })
        .unwrap_or(false)
    }
}

fn commit(e: &mut Editor, view: Option<View>) -> Result<(), String> {
    // Use the latest composition and pan even if they changed during loading.
    let previous = e.view.clone();
    let mut next = view.unwrap_or_else(|| previous.clone());
    next.pan_x = previous.pan_x;
    next.pan_y = previous.pan_y;
    next.mask = e.stream.mask;
    e.body.set_adipose(next.mask & ADIPOSE != 0)?;
    e.view = next;
    if let Err(error) = e.draw() {
        e.view = previous;
        e.body.set_adipose(e.view.mask & ADIPOSE != 0)?;
        return Err(error);
    }
    Ok(())
}

pub(super) fn oral_surfaces() {
    let request = with_editor(|e| {
        let layers = &e.stream;
        (e.playback.uses_teeth()
            && layers.mask & SKIN != 0
            && layers.active.is_none()
            && layers.missing.iter().any(|s| s.needed(TEETH)))
        .then_some((e.id, layers.mask))
    })
    .flatten();
    if let Some((id, mask)) = request
        && let Some(load) = Request::begin(mask)
    {
        text("jawStatus", "Loading teeth...");
        el("jawStatus").set_hidden(false);
        let signal = load.signal.clone();
        spawn_local(async move {
            let ok = load.run(None, || false).await;
            if with_editor(|e| e.id) == Some(id) {
                el("jawStatus").set_hidden(ok || signal.aborted());
                if !ok && !signal.aborted() {
                    text(
                        "jawStatus",
                        "Could not load teeth. Adjust the jaw to retry.",
                    );
                }
            }
        });
    }
}

pub(super) fn select(mask: u32) {
    if let Some(request) = Request::begin(mask) {
        spawn_local(async move {
            request.run(None, || false).await;
        });
    }
}

pub(super) async fn set_view(view: View, revoked: impl Fn() -> bool) -> bool {
    let Some(request) = Request::begin(view.mask) else {
        return false;
    };
    request.run(Some(view), revoked).await
}
