//! Event-driven Rust browser host. The only long-lived owner of the model
//! is the unlocked editor. A superseded request has no route to publish.
mod agent;
mod camera;
mod design;
mod dom;
mod export;
mod legs;
mod pack;
mod playback;
mod stream;
mod style;
use crate::body::Body;
use crate::identity::Identity;
use camera::View;
use design::Design;
use dom::{count, document, el, input, on, select, text, window};
use human_body_render::Pose;
use human_life::{fat, recipe};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    AbortController, AbortSignal, HtmlButtonElement, HtmlProgressElement, KeyboardEvent,
    StorageEvent,
};

const AGE: &str = "HumanGenProc.adult-confirmed.v1";
thread_local! {
    static EDITOR:RefCell<Option<Editor>>=const{RefCell::new(None)};
    static LOAD:RefCell<Option<AbortController>>=const{RefCell::new(None)};
    static NEXT:Cell<u32>=const{Cell::new(0)};
    static VIEW_CHANGED:Cell<bool>=const{Cell::new(false)};
    static QUEUED:Cell<bool>=const{Cell::new(false)};
}

struct Editor {
    id: u32,
    body: Body,
    design: Design,
    inventory: Value,
    view: View,
    seed: Option<u32>,
    english: Option<usize>,
    key: String,
    detail: String,
    modified: bool,
    thigh_fit: bool,
    stream: stream::Layers,
    playback: playback::Playback,
    #[cfg(feature = "exterior")]
    walk: playback::WalkRequest,
    look: Identity,
}

impl Editor {
    fn render(&mut self) -> Result<(), String> {
        self.body.renderer.thigh_registration = self.thigh_fit;
        self.body.renderer.set_pose(match self.playback.frame() {
            (1, t) => Pose::Walk(t),
            (2, t) => Pose::Idle(t),
            (3, t) => Pose::Look(t),
            _ => Pose::Rest,
        });
        self.body.draw(
            &self.view,
            self.design.height_cm(),
            self.design.composition(),
        )
    }

    fn draw(&mut self) -> Result<(), String> {
        self.render()?;
        camera::sync(&self.view);
        Ok(())
    }

    fn snapshot(&self) -> Result<Value, String> {
        let (mut controls, groom) = self.design.snapshot()?;
        controls["appearance"] = json!(self.look);
        Ok(
            json!({"version":1,"seed":self.seed,"state":self.key,"view":self.view,
            "detail":self.detail,"groom":groom,"controls":controls,"motion":self.playback.snapshot()}),
        )
    }

    fn status(&self) {
        let selected = self.english.filter(|_| !self.modified).map(|i| ENGLISH[i]);
        select("englishPreset").set_value(&selected.map(|n| n.to_string()).unwrap_or_default());
        let label = if let Some(i) = self.english.filter(|_| !self.modified) {
            format!("English {:02} / 1300s", i + 1)
        } else {
            match (self.seed, self.modified) {
                (Some(seed), true) => format!("Edited seed {seed}"),
                (Some(_), false) => "Seed applied".to_owned(),
                (None, true) => "Custom settings".to_owned(),
                (None, false) if self.key.is_empty() => "Original model".to_owned(),
                _ => "Body preset".to_owned(),
            }
        };
        text("seedStatus", &label);
    }

    fn publish(&mut self) -> Result<(), String> {
        self.inventory["strands"] = 204380.into();
        self.inventory["points"] = 1433542.into();
        self.design
            .apply(&mut self.body, &mut self.inventory, &self.key)?;
        self.publish_ui()
    }

    fn publish_ui(&mut self) -> Result<(), String> {
        input("thighFit").set_checked(self.thigh_fit);
        for field in ["regions", "strands", "points"] {
            text(
                field,
                &count(
                    self.inventory[field]
                        .as_u64()
                        .ok_or("Invalid guide inventory")?,
                ),
            );
        }
        style::apply(self, self.look)?;
        style::sync(&self.look);
        self.sync_playback();
        self.draw()?;
        let dataset = el("studio").dataset();
        dataset.set("design", &self.key).unwrap_throw();
        dataset.set("state", &self.key).unwrap_throw();
        dataset
            .set("gpuBytes", &self.body.geometry_bytes().to_string())
            .unwrap_throw();
        input("seed").set_value(&self.seed.map(|s| s.to_string()).unwrap_or_default());
        self.status();
        text("notice", "");
        Ok(())
    }
}

fn with_editor<T>(f: impl FnOnce(&mut Editor) -> T) -> Option<T> {
    EDITOR.with_borrow_mut(|current| current.as_mut().map(f))
}

fn edited() {
    with_editor(|e| {
        if !e.modified {
            e.modified = true;
            e.status();
        }
    });
}

// During a pointer or slider drag, render only the final camera for each
// presentation interval. A resting, hidden or locked page has no draw loop.
fn request_draw() {
    VIEW_CHANGED.set(true);
    schedule_frame();
}

fn schedule_frame() {
    if QUEUED.replace(true) {
        return;
    }
    let frame = Closure::once_into_js(|timestamp_ms: f64| {
        QUEUED.set(false);
        if document().hidden() || el("stage").inert() {
            return;
        }
        let update = VIEW_CHANGED.replace(false);
        let result = with_editor(|e| {
            let again = e.playback.advance(timestamp_ms);
            let result = if update { e.draw() } else { e.render() };
            result.map(|_| again)
        });
        match result {
            Some(Ok(true)) => schedule_frame(),
            Some(Err(error)) => lock(&error),
            _ => {}
        }
    });
    if window()
        .request_animation_frame(frame.unchecked_ref())
        .is_err()
    {
        QUEUED.set(false)
    }
}

fn disable(id: &str, disabled: bool) {
    el(id)
        .unchecked_into::<HtmlButtonElement>()
        .set_disabled(disabled)
}
fn busy(active: bool) {
    let gated = el("studio").hidden();
    let node = el(if gated { "gate" } else { "studio" });
    if active {
        node.set_attribute("aria-busy", "true").unwrap_throw();
    } else {
        for name in ["gate", "studio"] {
            el(name).remove_attribute("aria-busy").unwrap_throw();
        }
    }
    input("age").set_disabled(active);
    disable("continue", active || !input("age").checked());
    select("detail").set_disabled(active);
    el("exportMenu").set_inert(active);
    if !active {
        for name in ["stage", "inspector", "reference"] {
            el(name).set_inert(false);
        }
    }
}

fn cancel() {
    if let Some(old) = LOAD.take() {
        old.abort();
    }
}
fn begin() -> AbortSignal {
    cancel();
    let task = AbortController::new().unwrap_throw();
    let signal = task.signal();
    LOAD.set(Some(task));
    busy(true);
    signal
}
fn complete() {
    LOAD.take();
    busy(false);
}
fn progress(label: &str, percent: f64) {
    let bar: HtmlProgressElement = el("progress").unchecked_into();
    bar.set_hidden(false);
    bar.set_value(percent);
    text("entryStatus", label);
    if !el("studio").hidden() {
        text("notice", label);
    }
}
fn remember(accepted: bool) {
    if let Ok(Some(storage)) = window().local_storage() {
        let _ = if accepted {
            storage.set_item(AGE, "yes")
        } else {
            storage.remove_item(AGE)
        };
    }
}
fn confirmed() -> bool {
    window()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(AGE).ok().flatten())
        .as_deref()
        == Some("yes")
}

fn lock(message: &str) {
    legs::dismiss();
    cancel();
    agent::dispose();
    EDITOR.take();
    el("studio").set_hidden(true);
    el("gate").set_hidden(false);
    input("age").set_checked(false);
    busy(false);
    el("layers").set_text_content(None);
    el("progress").set_hidden(true);
    text("entryStatus", message);
    el("entryStatus").set_class_name(if message.is_empty() { "" } else { "error" });
}

struct Start {
    seed: Option<u32>,
    english: Option<usize>,
    recipe: Option<recipe::Recipe>,
    key: String,
}
impl Start {
    fn from_seed(seed: Option<u32>) -> Self {
        match seed {
            None => Self {
                seed,
                english: None,
                recipe: None,
                key: String::new(),
            },
            Some(n) => {
                // All sources (URL, input and randomiser) enforce the same domain.
                let v = recipe::generate(n).expect("validated seed");
                let key = fat::sample(f64::from(v.fat_percent))
                    .expect("evaluated seed")
                    .key;
                Self {
                    seed,
                    key: key.to_owned(),
                    english: None,
                    recipe: Some(v),
                }
            }
        }
    }
    fn historical(index: usize) -> Self {
        let mut start = Self::from_seed(Some(ENGLISH[index]));
        start.english = Some(index);
        start.recipe = Some(crate::english::design(index).1);
        start
    }
    fn look(&self) -> Identity {
        self.english
            .map(|i| crate::english::design(i).0)
            .unwrap_or_else(|| Identity::seeded(self.seed))
    }
    fn initial() -> Self {
        let hash = window().location().hash().unwrap_or_default();
        if let Some(n) = hash
            .strip_prefix("#english-1300s=")
            .and_then(|s| s.parse::<usize>().ok())
            && (1..=ENGLISH.len()).contains(&n)
        {
            return Self::historical(n - 1);
        }
        if hash == "#reference" || hash == "#assembly" {
            return Self::from_seed(None);
        }
        if let Some(percent) = hash
            .strip_prefix("#preset=")
            .and_then(|v| v.parse::<u8>().ok())
            && let Ok(sample) = fat::sample(f64::from(percent))
        {
            return Self {
                seed: None,
                key: sample.key.to_owned(),
                english: None,
                recipe: None,
            };
        }
        let seed = hash
            .strip_prefix("#seed=")
            .filter(|s| s.len() <= 6 && s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(random);
        Self::from_seed(Some(seed))
    }
    fn link(&self) {
        if self.seed.is_none()
            && self.key.is_empty()
            && window().location().hash().as_deref() == Ok("#assembly")
        {
            return;
        }
        let hash = if let Some(i) = self.english {
            format!("#english-1300s={:02}", i + 1)
        } else {
            match self.seed {
                Some(seed) => format!("#seed={seed}"),
                None if self.key.is_empty() => "#reference".to_owned(),
                None => format!("#preset={}", &self.key[4..]),
            }
        };
        if let Ok(history) = window().history() {
            let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&hash));
        }
    }
}
fn random() -> u32 {
    (js_sys::Math::random() * 1_000_000.).floor() as u32
}

fn inventory(data: &Value) -> Result<(), String> {
    camera::populate(data)?;
    let layers = data["layers"].as_array().ok_or("Missing layers")?;
    for key in ["meshes", "vertices", "triangles"] {
        let n = layers
            .iter()
            .map(|row| row[key].as_u64().unwrap_or(0))
            .sum();
        text(key, &count(n));
    }
    text("resolution", &format!("{} / 457", data["upgraded"]));
    text(
        "materials",
        "Sampled skin and tissue colours. Approximate real-time shading.",
    );
    Ok(())
}

// Cold entry and explicit detail changes are the only device-creation paths.
fn open(start: Option<Start>) {
    let signal = begin();
    let detail = select("detail").value();
    let mask = stream::opening_mask();
    let key = start
        .as_ref()
        .map(|s| s.key.clone())
        .or_else(|| with_editor(|e| e.key.clone()))
        .unwrap_or_default();
    el("entryStatus").set_class_name("");
    if start.is_none() {
        with_editor(|e| {
            e.playback.suspend();
            #[cfg(feature = "exterior")]
            e.walk.cancel();
        });
        for name in ["stage", "inspector", "reference"] {
            el(name).set_inert(true);
        }
    }
    spawn_local(async move {
        let loaded = pack::open(
            &signal,
            el("viewport").unchecked_into(),
            &detail,
            &key,
            mask,
        )
        .await;
        if signal.aborted() {
            return;
        }
        let result = loaded.and_then(|(body, data, stream)| {
            inventory(&data)?;
            let mut editor = if let Some(s) = &start {
                let design = Design::new(&body, s.recipe.as_ref(), &key)?;
                let id = NEXT.get().wrapping_add(1);
                NEXT.set(id);
                Editor {
                    id,
                    body,
                    design,
                    inventory: data,
                    view: View {
                        mask: stream.mask(),
                        ..View::default()
                    },
                    stream,
                    look: s.look(),
                    english: s.english,
                    playback: playback::Playback::default(),
                    #[cfg(feature = "exterior")]
                    walk: playback::WalkRequest::default(),
                    key,
                    detail,
                    seed: s.seed,
                    modified: false,
                    thigh_fit: s.seed.is_some(),
                }
            } else {
                let mut previous = EDITOR.take().ok_or("The studio was locked")?;
                previous.body = body;
                previous.playback.suspend();
                previous.view.mask = stream.mask();
                previous.stream = stream;
                previous.inventory = data;
                previous.detail = detail;
                previous
            };
            editor.publish()?;
            EDITOR.set(Some(editor));
            Ok(())
        });
        match result {
            Ok(()) => {
                complete();
                el("gate").set_hidden(true);
                el("studio").set_hidden(false);
                if let Some(s) = start {
                    s.link();
                    agent::register();
                } else {
                    request_draw();
                }
            }
            Err(error) => lock(&error),
        }
    });
}

fn change_fat(key: String, percent: u32) {
    if with_editor(|e| e.key == key) == Some(true) {
        cancel();
        complete();
        let changed = with_editor(|e| {
            let changed = e.design.set_percent(percent);
            e.design.reset_fat();
            e.status();
            changed
        });
        if changed == Some(true) {
            edited();
            request_draw();
        }
        return;
    }
    change(key, None, Some(percent));
}
use crate::english::SEEDS as ENGLISH;

fn bind_presets() {
    let menu = select("englishPreset");
    let prompt = dom::create("option");
    prompt.set_text_content(Some("White English / 1300s"));
    prompt.set_attribute("value", "").unwrap_throw();
    prompt.set_attribute("disabled", "").unwrap_throw();
    menu.append_child(&prompt).unwrap_throw();
    for (index, seed) in ENGLISH.iter().copied().enumerate() {
        let (look, recipe) = crate::english::design(index);
        let cut = crate::identity::CUTS[look.haircut as usize];
        let row = dom::create("option");
        row.set_attribute("value", &seed.to_string()).unwrap_throw();
        row.set_text_content(Some(&format!(
            "1300s English {:02} / {cut} / {:.1} cm",
            index + 1,
            recipe.height_mm / 10.
        )));
        menu.append_child(&row).unwrap_throw();
    }
    on(&el("englishPreset"), "change", |_| {
        if let Ok(seed) = select("englishPreset").value().parse::<u32>()
            && let Some(index) = ENGLISH.iter().position(|&n| n == seed)
        {
            let start = Start::historical(index);
            change(start.key.clone(), Some(start), None);
        }
    });
}

fn regenerate(seed: Option<u32>) {
    let start = Start::from_seed(seed);
    change(start.key.clone(), Some(start), None);
}

// No reimport, editor rebind or camera replacement on a seed/fat change.
// A new request cancels stale reads before they can touch the active model.
fn change(key: String, start: Option<Start>, percent: Option<u32>) {
    let signal = begin();
    if start.is_some() {
        text("seedStatus", "Applying seed…");
    }
    spawn_local(async move {
        let Some(mask) = with_editor(|e| e.view.mask) else {
            return;
        };
        let mut delta = pack::changes(&signal, &key, mask).await;
        // A reveal can finish while an exterior-only composition is being
        // fetched. Never publish an incomplete shape to a visible layer.
        if cfg!(feature = "exterior")
            && !signal.aborted()
            && delta.is_ok()
            && mask & pack::ADIPOSE == 0
            && with_editor(|e| e.view.mask & pack::ADIPOSE != 0) == Some(true)
        {
            delta = pack::changes(&signal, &key, mask | pack::ADIPOSE).await;
        }
        if signal.aborted() {
            return;
        }
        let result = with_editor(|e| -> Result<(), String> {
            e.design.switch(
                &mut e.body,
                &mut e.inventory,
                &key,
                delta?,
                start.as_ref().map(|s| s.recipe.as_ref()),
            )?;
            if let Some(s) = &start {
                e.seed = s.seed;
                e.thigh_fit = s.seed.is_some();
                e.look = s.look();
                e.english = s.english;
                e.modified = false;
            } else {
                if let Some(percent) = percent {
                    e.design.set_percent(percent);
                    e.design.reset_fat();
                }
                e.modified = true;
            }
            e.key = key;
            #[cfg(feature = "exterior")]
            e.stream.composition_changed(&e.key);
            e.publish_ui()?;
            if let Some(s) = start {
                s.link();
            }
            Ok(())
        });
        complete();
        if let Some(Err(error)) = result {
            with_editor(|e| {
                e.design.reset_fat();
                e.status();
            });
            text("notice", &format!("Composition unchanged. {error}"));
        }
    });
}

fn apply_seed() {
    let field = input("seed");
    if !field.report_validity() || !field.value_as_number().is_finite() {
        text("seedStatus", "Choose 0 to 999999");
        return;
    }
    regenerate(Some(field.value_as_number() as u32));
}

#[wasm_bindgen]
pub fn start_studio() {
    if window().top().ok().flatten().as_ref() != Some(&window())
        || !matches!(
            window().location().hostname().as_deref(),
            Ok("localhost" | "127.0.0.1" | "[::1]")
        )
    {
        lock("Use the local studio address.");
        return;
    }
    let contours = el("contours");
    for i in 0..32 {
        let path = document()
            .create_element_ns(Some("http://www.w3.org/2000/svg"), "path")
            .unwrap_throw();
        path.set_attribute(
            "d",
            &format!(
                "M-4 {} C150 {} 230 {} 444 {}",
                10 + 2 * i,
                240 - 6 * i,
                -192 + 9 * i,
                44 + 2 * i
            ),
        )
        .unwrap_throw();
        path.set_attribute("opacity", &(0.38 + 0.017 * f64::from(i)).to_string())
            .unwrap_throw();
        contours.append_child(&path).unwrap_throw();
    }
    camera::bind();
    legs::bind();
    on(&el("thighFit"), "change", |_| {
        with_editor(|e| e.thigh_fit = input("thighFit").checked());
        request_draw();
    });
    design::bind();
    style::bind();
    bind_presets();
    playback::bind();
    export::bind();
    on(&el("age"), "change", |_| {
        disable("continue", !input("age").checked())
    });
    on(&el("leave"), "click", |_| {
        remember(false);
        let _ = window().location().replace("about:blank");
    });
    on(&el("entry"), "submit", |event| {
        event.prevent_default();
        if event.is_trusted() && input("age").checked() && !input("age").disabled() {
            remember(true);
            open(Some(Start::initial()));
        }
    });
    on(&el("lock"), "click", |_| {
        remember(false);
        lock("");
        let _ = window().location().reload();
    });
    on(&window(), "storage", |event| {
        if let Some(e) = event.dyn_ref::<StorageEvent>()
            && e.key().is_none_or(|k| k == AGE)
            && !confirmed()
        {
            lock("");
        }
    });
    on(&window(), "pagehide", |_| lock(""));
    on(&window(), "pageshow", |event| {
        if js_sys::Reflect::get(&event, &"persisted".into())
            .ok()
            .and_then(|x| x.as_bool())
            == Some(true)
        {
            let _ = window().location().reload();
        }
    });
    on(&document(), "visibilitychange", |_| {
        with_editor(|e| e.playback.suspend());
        if !document().hidden() {
            request_draw();
        }
    });
    on(&el("detail"), "change", |_| open(None));
    on(&el("applySeed"), "click", |_| apply_seed());
    on(&el("seed"), "keydown", |e| {
        if e.dyn_ref::<KeyboardEvent>()
            .is_some_and(|k| k.key() == "Enter")
        {
            apply_seed();
        }
    });
    on(&el("reference"), "click", |_| regenerate(None));
    on(&el("randomSeed"), "click", |_| {
        let mut n = random();
        if with_editor(|e| e.seed) == Some(Some(n)) {
            n = (n + 1) % 1_000_000;
        }
        regenerate(Some(n));
    });
    input("age").set_disabled(false);
    if confirmed() {
        open(Some(Start::initial()));
    }
}
