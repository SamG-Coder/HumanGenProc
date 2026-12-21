//! Live style cards. One detached surface is reused across the visible
//! library. Yield to the main viewport between cards and cancel stale work.
use super::{Editor, design, dom::*, style, with_editor};
use crate::camera::{Layers, View};
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlDetailsElement};

#[derive(Clone, Copy)]
pub(super) enum Look {
    Hair(u8, u8),
    Beard(usize),
    Brow(u8),
}

thread_local! {
    static CARDS:RefCell<Vec<(String,Look)>>=const{RefCell::new(Vec::new())};
    static REV:Cell<u32>=const{Cell::new(0)};
    static PENDING:Cell<Option<i32>>=const{Cell::new(None)};
}

pub(super) fn add(group: &str, id: String, name: &str, look: Look) {
    let button = create("button");
    button.set_id(&id);
    button.set_title(&format!("Apply {name}"));
    let target: HtmlCanvasElement = create("canvas").unchecked_into();
    target.set_width(176);
    target.set_height(180);
    target.set_attribute("aria-hidden", "true").unwrap_throw();
    button.append_child(&target).unwrap_throw();
    let title = create("span");
    title.set_text_content(Some(name));
    button.append_child(&title).unwrap_throw();
    el(group).append_child(&button).unwrap_throw();
    on(&button, "click", move |_| match look {
        Look::Hair(cut, profile) => style::hair_preset(cut, profile),
        Look::Beard(i) => design::beard_preset(i),
        Look::Brow(i) => design::brow_preset(i),
    });
    CARDS.with_borrow_mut(|cards| cards.push((id, look)));
}

pub(super) fn bind() {
    for (i, label) in crate::identity::CUTS.iter().enumerate() {
        add(
            "hairLooks",
            format!("cut{i}"),
            label,
            Look::Hair(i as u8, 0),
        );
    }
    add(
        "hairLooks",
        "fullerSides".into(),
        "Fuller sides",
        Look::Hair(3, 1),
    );
    for (i, name) in ["Natural", "Brushed up", "Arched", "Straight", "Fine"]
        .iter()
        .enumerate()
    {
        add(
            "browLooks",
            format!("browLooks{i}"),
            name,
            Look::Brow(i as u8),
        );
    }
    on(&el("groomLibrary"), "toggle", |_| refresh());
    for tab in ["viewSimulation", "viewMotion", "viewLayers"] {
        on(&el(tab), "change", |_| refresh());
    }
    on(&document(), "visibilitychange", |_| refresh());
}

fn visible() -> bool {
    el("groomLibrary")
        .unchecked_into::<HtmlDetailsElement>()
        .open()
        && input("viewSimulation").checked()
        && !document().hidden()
}

pub(super) fn changed() {
    if visible() {
        schedule(150);
    }
}

pub(super) fn refresh() {
    schedule(0);
}

fn schedule(wait_ms: i32) {
    let revision = REV.get().wrapping_add(1);
    REV.set(revision);
    if !visible() {
        with_editor(|e| e.body.renderer.release_thumbnail());
        return;
    }
    el("groomLibrary")
        .set_attribute("aria-busy", "true")
        .unwrap_throw();
    text("lookStatus", "Updating previews…");
    CARDS.with_borrow(|cards| {
        for (id, _) in cards {
            if let Some(canvas) = el(id).first_element_child() {
                let _ = canvas.remove_attribute("data-ready");
            }
        }
    });
    // Coalesce slider drags without retaining one closure per event.
    if PENDING.get().is_some() {
        return;
    }
    delay(revision, wait_ms);
}

fn delay(revision: u32, wait_ms: i32) {
    let cb = Closure::once_into_js(move || {
        PENDING.set(None);
        if !visible() {
            return;
        }
        if revision != REV.get() {
            delay(REV.get(), 150);
            return;
        }
        let mut jobs = CARDS.with_borrow(Clone::clone);
        let area = el("inspector").get_bounding_client_rect();
        jobs.sort_by_key(|(id, _)| {
            let rect = el(id).get_bounding_client_rect();
            rect.bottom() >= area.top() && rect.top() <= area.bottom()
        });
        frame(revision, jobs);
    });
    PENDING.set(
        window()
            .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), wait_ms)
            .ok(),
    );
}

fn frame(revision: u32, mut jobs: Vec<(String, Look)>) {
    let callback = Closure::once_into_js(move || {
        if revision != REV.get() || !visible() {
            return;
        }
        if let Some((id, look)) = jobs.pop() {
            let ok = with_editor(|editor| paint(editor, &id, look)).is_some_and(|r| r.is_ok());
            if !ok {
                text(
                    "lookStatus",
                    "Preview unavailable. You can still select a style.",
                );
                el("groomLibrary")
                    .remove_attribute("aria-busy")
                    .unwrap_throw();
                return;
            }
        }
        if jobs.is_empty() {
            el("groomLibrary")
                .remove_attribute("aria-busy")
                .unwrap_throw();
            text("lookStatus", "");
        } else {
            frame(revision, jobs);
        }
    });
    let _ = window().request_animation_frame(callback.unchecked_ref());
}

fn paint(editor: &mut Editor, id: &str, look: Look) -> Result<(), JsValue> {
    let surface: HtmlCanvasElement = el("lookSurface").unchecked_into();
    let mut view = View {
        mask: Layers::from_inventory(&editor.inventory)?.surface_mask,
        ..Default::default()
    };
    view.reframe("head".into());
    let (cut, groom) = match look {
        Look::Hair(c, p) => (Some((c, editor.seed.unwrap_or(511), p)), None),
        Look::Beard(index) => (None, Some(editor.design.styled(index)?)),
        Look::Brow(index) => {
            view.zoom = 10.;
            (None, Some(editor.design.brows(index)))
        }
    };
    editor.body.thumbnail(
        surface.clone(),
        REV.get(),
        &view,
        cut,
        groom,
        (editor.design.height_cm(), editor.design.composition()),
    )?;
    let target = el(id)
        .first_element_child()
        .ok_or("Missing card")?
        .dyn_into::<HtmlCanvasElement>()?;
    let context = target
        .get_context("2d")?
        .ok_or("No 2d target")?
        .dyn_into::<CanvasRenderingContext2d>()?;
    context.draw_image_with_html_canvas_element_and_dw_and_dh(&surface, 0., 0., 176., 180.)?;
    target.set_attribute("data-ready", "true")?;
    Ok(())
}
