//! Bind the camera once. Model changes can replace the editor without replacing the canvas.
use super::dom::{count, create, el, on, select, text};
use super::{request_draw, stream, with_editor};
pub(super) use crate::camera::View;
use crate::camera::{AVAILABLE, Layers};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::f64::consts::{FRAC_PI_2, PI};
use wasm_bindgen::prelude::*;
use web_sys::{
    FocusOptions, HtmlCanvasElement, HtmlElement, HtmlInputElement, KeyboardEvent, PointerEvent,
    WheelEvent,
};

const ANGLES: [(&str, f64); 3] = [("front", 0.), ("side", FRAC_PI_2), ("back", PI)];

// Stable web-sys inherits integer MouseEvent coordinates. PointerEvent also
// reports fractional CSS pixels, including for touch and scaled displays.
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(extends = PointerEvent, js_name = PointerEvent)]
    type Pointer;
    #[wasm_bindgen(method, getter = clientX)]
    fn x(this: &Pointer) -> f64;
    #[wasm_bindgen(method, getter = clientY)]
    fn y(this: &Pointer) -> f64;
}

#[derive(Default)]
struct Toolbar {
    presets: [(&'static str, u32); 5],
    mask: u32,
    zoom_percent: u32,
    angle: Option<&'static str>,
}

#[derive(Clone, Copy)]
struct Drag {
    pointer: i32,
    x: f64,
    y: f64,
    pan: bool,
}

thread_local! {
    static TOOLBAR: RefCell<Toolbar> = RefCell::default();
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
}

fn toggle(parent: &HtmlElement, label: &str, bits: u32, n: u64) {
    let row = create("label");
    let input = create("input").unchecked_into::<HtmlInputElement>();
    input.set_type("checkbox");
    input.set_value(&bits.to_string());
    row.append_child(&input).unwrap_throw();
    row.append_with_str_1(label).unwrap_throw();
    if n > 0 {
        let note = create("small");
        note.set_text_content(Some(&count(n)));
        note.set_title(if label == "Hair" {
            "Hair regions"
        } else {
            "Meshes"
        });
        row.append_child(&note).unwrap_throw();
    }
    parent.append_child(&row).unwrap_throw();
}

pub(super) fn populate(inventory: &Value) -> Result<(), String> {
    let layers = Layers::from_inventory(inventory)?;
    let root = el("layers");
    if root.child_element_count() == 0 {
        for (label, mask) in layers.groups {
            let group = create("details");
            if label != "Skeleton" {
                group.set_attribute("open", "").unwrap_throw();
            }
            let summary = create("summary");
            summary.set_text_content(Some(label));
            group.append_child(&summary).unwrap_throw();
            toggle(&group, "Entire group", mask, 0);
            for layer in &layers.entries {
                if layer.bit & mask != 0 {
                    toggle(&group, &layer.name, layer.bit, layer.count);
                }
            }
            root.append_child(&group).unwrap_throw();
        }
    }
    TOOLBAR.replace(Toolbar {
        presets: layers.presets,
        ..Toolbar::default()
    });
    DRAG.set(None);
    Ok(())
}

fn pressed(id: &str, active: bool) {
    let button = el(id);
    let value = if active { "true" } else { "false" };
    if button.get_attribute("aria-pressed").as_deref() != Some(value) {
        button.set_attribute("aria-pressed", value).unwrap_throw();
    }
}

fn sync_toggle(input: &HtmlInputElement, visible: u32, bits: u32) {
    let selected = visible & bits;
    let checked = selected == bits;
    let partial = !checked && selected != 0;
    if input.checked() != checked {
        input.set_checked(checked);
    }
    if input.indeterminate() != partial {
        input.set_indeterminate(partial);
    }
}

// Checkboxes represent the requested combination, including an in-flight
// selection. The count and active preset always describe the rendered mask.
pub(super) fn checks(mask: u32) {
    let inputs = el("layers").query_selector_all("input").unwrap_throw();
    for index in 0..inputs.length() {
        let input = inputs
            .item(index)
            .unwrap_throw()
            .unchecked_into::<HtmlInputElement>();
        if let Ok(bits) = input.value().parse() {
            sync_toggle(&input, mask, bits);
        }
    }
}

pub(super) fn sync(view: &View) {
    let focus = select("focus");
    if focus.value() != view.focus {
        focus.set_value(&view.focus);
    }
    if el("notice").has_child_nodes() {
        text("notice", "");
    }
    // During an orbit or pan, usually none of the controls change.
    TOOLBAR.with_borrow_mut(|bar| {
        let angle = ANGLES
            .iter()
            .find(|(_, yaw)| view.yaw == *yaw && view.pitch == 0.)
            .map(|&(id, _)| id);
        if bar.zoom_percent == 0 || angle != bar.angle {
            for (id, _) in ANGLES {
                pressed(id, angle == Some(id));
            }
            bar.angle = angle;
        }
        let percent = (view.zoom * 100.).round() as u32;
        if percent != bar.zoom_percent {
            text("zoom", &format!("{percent}%"));
            bar.zoom_percent = percent;
        }
        if view.mask == bar.mask {
            return;
        }
        if bar.mask == 0 {
            checks(view.mask);
        }
        bar.mask = view.mask;
        el("studio")
            .dataset()
            .set("layerMask", &view.mask.to_string())
            .unwrap_throw();
        text(
            "visible",
            &format!(
                "{} / {} visible",
                view.mask.count_ones(),
                AVAILABLE.count_ones()
            ),
        );
        text(
            "privacyStatus",
            if human_body_render::bones_only(view.mask) {
                "Skeleton"
            } else if human_body_render::locomotor_only(view.mask) {
                "Musculoskeletal"
            } else {
                "Boxer briefs"
            },
        );
        for (id, bits) in bar.presets {
            pressed(id, view.mask == bits);
        }
    });
}

fn change(update: impl FnOnce(&mut View)) {
    if with_editor(|editor| update(&mut editor.view)).is_some() {
        request_draw();
    }
}

fn adjust(yaw: f64, pitch: f64, factor: f64) {
    change(|view| view.adjust(yaw, pitch, factor));
}

fn bind_layers() {
    on(&el("layerPanel"), "click", |event| {
        let Some(target) = event
            .target()
            .and_then(|t| t.dyn_into::<HtmlElement>().ok())
        else {
            return;
        };
        let id = target.id();
        let preset = TOOLBAR.with_borrow(|bar| bar.presets.into_iter().find(|&(key, _)| key == id));
        if let Some((_, mask)) = preset.filter(|&(_, mask)| mask != 0) {
            stream::select(mask);
        }
    });
    on(&el("layers"), "change", |event| {
        let Some(input) = event
            .target()
            .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
        else {
            return;
        };
        let Ok(bits) = input.value().parse::<u32>() else {
            return;
        };
        if bits == 0 || bits & !AVAILABLE != 0 {
            return;
        }
        let next = with_editor(|editor| {
            let mut requested = editor.view.clone();
            requested.mask = editor.stream.mask();
            if requested.toggle(bits, input.checked()) {
                return Some(requested.mask);
            }
            sync_toggle(&input, requested.mask, bits);
            text("layerStatus", "Keep at least one layer visible.");
            None
        });
        if let Some(Some(mask)) = next {
            stream::select(mask);
        }
    });
}

fn bind_pointer() {
    let canvas = el("viewport");
    on(&canvas, "pointerdown", |event| {
        let event = event.unchecked_into::<Pointer>();
        if !event.is_primary() || event.button() > 1 {
            return;
        }
        event.prevent_default();
        let canvas = el("viewport");
        let options = FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = canvas.focus_with_options(&options);
        if canvas.set_pointer_capture(event.pointer_id()).is_err() {
            return;
        }
        DRAG.set(Some(Drag {
            pointer: event.pointer_id(),
            x: event.x(),
            y: event.y(),
            pan: event.shift_key()
                || event.button() == 1
                || el("pan").get_attribute("aria-pressed").as_deref() == Some("true"),
        }));
    });
    on(&canvas, "lostpointercapture", |_| DRAG.set(None));
    on(&canvas, "pointermove", |event| {
        let Some(drag) = DRAG.get() else { return };
        let event = event.unchecked_into::<Pointer>();
        if drag.pointer != event.pointer_id() {
            return;
        }
        let (x, y) = (event.x(), event.y());
        let (dx, dy) = (x - drag.x, y - drag.y);
        DRAG.set(Some(Drag { x, y, ..drag }));
        if drag.pan {
            let canvas = el("viewport").unchecked_into::<HtmlCanvasElement>();
            let client = [
                f64::from(canvas.client_width()),
                f64::from(canvas.client_height()),
            ];
            let image = [f64::from(canvas.width()), f64::from(canvas.height())];
            change(|view| view.pan(dx, dy, client, image));
        } else {
            change(|view| view.orbit_drag(dx, dy));
        }
    });
    on(&canvas, "wheel", |event| {
        let event = event.unchecked_into::<WheelEvent>();
        if !event.ctrl_key() {
            event.prevent_default();
            adjust(0., 0., (-event.delta_y() * 0.001).exp());
        }
    });
}

pub(super) fn bind() {
    bind_layers();
    bind_pointer();
    for (id, yaw) in ANGLES {
        on(&el(id), "click", move |_| {
            change(|view| {
                view.yaw = yaw;
                view.pitch = 0.;
            })
        });
    }
    on(&el("focus"), "change", |_| {
        with_editor(|editor| {
            editor.view.reframe(select("focus").value());
            editor.view.fit_stride(editor.playback.needs_walk());
        });
        request_draw();
    });
    on(&el("pan"), "click", |_| {
        pressed(
            "pan",
            el("pan").get_attribute("aria-pressed").as_deref() != Some("true"),
        );
    });
    on(&el("reset"), "click", |_| change(View::reset));
    on(&el("plus"), "click", |_| adjust(0., 0., 1.2));
    on(&el("minus"), "click", |_| adjust(0., 0., 1. / 1.2));
    on(&el("viewport"), "keydown", |event| {
        let event = event.unchecked_into::<KeyboardEvent>();
        match event.key().as_str() {
            "ArrowLeft" => adjust(-0.1, 0., 1.),
            "ArrowRight" => adjust(0.1, 0., 1.),
            "ArrowUp" => adjust(0., -0.1, 1.),
            "ArrowDown" => adjust(0., 0.1, 1.),
            "Home" => el("reset").click(),
            "+" | "=" => el("plus").click(),
            "-" => el("minus").click(),
            _ => return,
        }
        event.prevent_default();
    });
}
