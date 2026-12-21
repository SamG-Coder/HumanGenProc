//! On-demand, fixed-camera comparison of the original rest layers. This
//! inspector never changes the studio selection, pose, camera or composition.
use super::dom::{create, el, input, on, select, text};
use super::{pack, with_editor};
use human_body_render::leg_depth::{Analysis, HEIGHT, Maps, PANELS, TOP, WIDTH};
use human_life::height;
use std::cell::RefCell;
use wasm_bindgen::{Clamped, prelude::*};
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    AbortController, CanvasRenderingContext2d, HtmlCanvasElement, HtmlDialogElement, ImageData,
    KeyboardEvent, PointerEvent,
};

struct Study {
    design: u8,
    angle: u8,
    mode: Analysis,
    request: Option<AbortController>,
    maps: Option<Maps>,
    pixels: [Vec<u8>; PANELS],
    point: [usize; 2],
    pinned: bool,
}

thread_local! {
    static STUDY: RefCell<Option<Study>> = const { RefCell::new(None) };
}

fn update(f: impl FnOnce(&mut Study)) {
    STUDY.with_borrow_mut(|slot| {
        if let Some(s) = slot {
            f(s)
        }
    })
}

fn dialog() -> HtmlDialogElement {
    el("legDialog").unchecked_into()
}

fn canvas(k: usize) -> HtmlCanvasElement {
    el(&format!("legMap{k}")).unchecked_into()
}

fn fail(message: &str) {
    el("legReadout").set_hidden(true);
    text("legPending", message);
    el("legRetry").set_hidden(false);
}

impl Study {
    fn cancel(&mut self) {
        if let Some(job) = self.request.take() {
            job.abort()
        }
    }

    fn probe(&self) {
        let Some(maps) = &self.maps else { return };
        let [x, y] = self.point;
        let samples = self.mode.probe(maps, y * WIDTH + x);
        let container = el("legMaps");
        for (key, n, dim) in [("--pick-x", x, WIDTH), ("--pick-y", y, HEIGHT)] {
            let p = (n as f32 + 0.5) * 100. / dim as f32;
            container
                .style()
                .set_property(key, &format!("{p:.3}%"))
                .unwrap_throw();
        }
        container.set_class_name(if self.pinned { "pinned" } else { "" });
        let level = (TOP - y as f32 - 0.5 - height::SOLE_MM as f32) * self.mode.scale;
        let state = if self.pinned { "Pinned" } else { "Probe" };
        text(
            "legProbe",
            &format!("{state} · {level:.1} mm above sole at reference stature"),
        );
        for (k, sample) in samples.iter().enumerate() {
            let value = if k == 4 && !self.mode.heat {
                "Aligned".into()
            } else if let Some(mm) = sample {
                format!("{mm:.1} mm")
            } else {
                "—".into()
            };
            text(&format!("legValue{k}"), &value)
        }
    }

    fn draw(&mut self) -> Result<(), JsValue> {
        self.mode.contours = input("legLines").checked();
        let heat = self.mode.heat;
        el("legHeat").set_attribute("aria-pressed", if heat { "true" } else { "false" })?;
        el("legDepth").set_attribute("aria-pressed", if heat { "false" } else { "true" })?;
        let Some(maps) = &self.maps else {
            return Ok(());
        };
        self.mode.paint(maps, &mut self.pixels);
        for (k, label) in self.mode.labels().into_iter().enumerate() {
            let node = canvas(k);
            let ctx = node
                .get_context("2d")?
                .ok_or("Canvas unavailable")?
                .dyn_into::<CanvasRenderingContext2d>()?;
            let image = ImageData::new_with_u8_clamped_array_and_sh(
                Clamped(&self.pixels[k]),
                WIDTH as u32,
                HEIGHT as u32,
            )?;
            ctx.put_image_data(&image, 0., 0.)?;
            node.set_attribute("aria-label", label)?;
            text(&format!("legTitle{k}"), label);
            let unit = if heat {
                format!("0 – {:.0}+ mm", self.mode.range(k))
            } else if k == 4 {
                "Projected layers".into()
            } else {
                format!("0 – {:.0} mm", self.mode.range(k))
            };
            text(&format!("legUnit{k}"), &unit);
        }
        el("legCrossing").set_hidden(!heat);
        el("legScale").set_class_name(if heat { "heat" } else { "depth" });
        text(
            "legScale",
            if heat {
                "Low to high · scale per map"
            } else {
                "Near to far · common depth scale"
            },
        );
        text(
            "legCaption",
            if heat {
                "The first two gaps run along the viewing ray. Nearest support is the shortest 3D distance to a bone or muscle surface. Neither measures fat alone. Shell thickness uses paired fat surfaces. Skin shift follows the same points from 12%."
            } else {
                "Depth starts at a common plane facing the legs. The overlay shows projected coverage in bone, muscle, fat and skin order. Stripes mark missing fat geometry. The central pelvis is excluded from the surface study."
            },
        );
        text("legPending", "");
        el("legRetry").set_hidden(true);
        el("legReadout").set_hidden(false);
        self.probe();
        Ok(())
    }

    fn refresh(&mut self) {
        if self.draw().is_err() {
            fail("Cannot display leg maps in this browser.")
        }
    }

    fn load(&mut self) {
        let Ok(angle @ 0..=3) = select("legAngle").value().parse::<u8>() else {
            return;
        };
        let Ok(percent @ 12..=32) = select("legPercent").value().parse::<u8>() else {
            return;
        };
        self.cancel();
        self.maps = None;
        if self.angle != angle {
            self.point = initial_point(angle);
            self.pinned = false;
        }
        self.angle = angle;
        self.mode.lateral = angle < 2;
        el("legReadout").set_hidden(true);
        el("legRetry").set_hidden(true);
        text("legPending", "Aligning measured surfaces…");
        let fitted = input("legFitted").checked();
        let task = AbortController::new().unwrap_throw();
        let signal = task.signal();
        self.request = Some(task);
        spawn_local(async move {
            let result = pack::leg_map(&signal, angle, percent, fitted).await;
            if signal.aborted() {
                return;
            }
            update(|study| {
                study.request = None;
                match result {
                    Ok(maps) => {
                        study.maps = Some(maps);
                        study.refresh();
                    }
                    Err(msg) => fail(&msg),
                }
            })
        });
    }
}

fn initial_point(angle: u8) -> [usize; 2] {
    let x = match angle {
        0 => -6,
        1 => 6,
        2 => 88,
        _ => -88,
    };
    [(WIDTH as i32 / 2 + x) as usize, TOP as usize - 565]
}

fn open() {
    let Some((seed, cm, design)) = with_editor(|e| {
        if e.playback.playing() {
            e.playback.toggle();
            e.sync_playback();
        }
        (
            e.seed,
            e.design.height_cm(),
            crate::design::fat_percent(&e.key).unwrap_throw() as u8,
        )
    }) else {
        return;
    };
    let label = seed.map_or("Reference".into(), |seed| format!("Seed {seed}"));
    text(
        "legSource",
        &format!("{label} · {cm:.1} cm · Design {design}% · Reference rest maps"),
    );
    let angle = 0;
    select("legAngle").set_value("0");
    select("legPercent").set_value(&design.to_string());
    input("legFitted").set_checked(input("thighFit").checked());
    input("legLines").set_checked(true);
    let mode = Analysis {
        heat: false,
        contours: true,
        lateral: true,
        scale: 1.,
    };
    let mut study = Study {
        design,
        angle,
        mode,
        request: None,
        maps: None,
        pixels: Default::default(),
        point: initial_point(angle),
        pinned: false,
    };
    study.refresh();
    if dialog().show_modal().is_err() {
        return;
    }
    STUDY.replace(Some(study));
    update(Study::load);
}

pub(super) fn dismiss() {
    if let Some(mut s) = STUDY.take() {
        s.cancel();
        // Clear the measured pixels and release the canvas backing stores.
        for k in 0..PANELS {
            canvas(k).set_width(WIDTH as u32)
        }
        el("legReadout").set_hidden(true);
    }
    if dialog().open() {
        dialog().close()
    }
}

fn pointer(k: usize, event: web_sys::Event, click: bool) {
    let Some(event) = event.dyn_ref::<PointerEvent>() else {
        return;
    };
    update(|s| {
        if s.pinned && !click {
            return;
        }
        let b = canvas(k).get_bounding_client_rect();
        let px = |v: f64, size: usize| ((v * size as f64) as usize).min(size - 1);
        s.point = [
            px((event.client_x() as f64 - b.x()) / b.width(), WIDTH),
            px((event.client_y() as f64 - b.y()) / b.height(), HEIGHT),
        ];
        if click {
            s.pinned = !s.pinned
        }
        s.probe();
    });
}

fn key(event: web_sys::Event) {
    let Some(e) = event.dyn_ref::<KeyboardEvent>() else {
        return;
    };
    let step = if e.shift_key() { 10 } else { 1 };
    update(|s| {
        let [x, y] = &mut s.point;
        match e.key().as_str() {
            "ArrowLeft" => *x = x.saturating_sub(step),
            "ArrowRight" => *x = (*x + step).min(WIDTH - 1),
            "ArrowUp" => *y = y.saturating_sub(step),
            "ArrowDown" => *y = (*y + step).min(HEIGHT - 1),
            "Enter" | " " => s.pinned = !s.pinned,
            _ => return,
        }
        e.prevent_default();
        s.probe();
    });
}

pub(super) fn bind() {
    if el("legOverlay").hidden() {
        return;
    }
    for percent in 12..=32 {
        let option = create("option");
        option
            .set_attribute("value", &percent.to_string())
            .unwrap_throw();
        option.set_text_content(Some(&format!("{percent}%")));
        select("legPercent").append_child(&option).unwrap_throw();
    }
    for k in 0..PANELS {
        let col = create("section");
        let area = create("div");
        area.set_class_name("leg-field");
        let node = create("canvas").unchecked_into::<HtmlCanvasElement>();
        node.set_id(&format!("legMap{k}"));
        node.set_tab_index(0);
        node.set_width(WIDTH as u32);
        node.set_height(HEIGHT as u32);
        let add = |tag: &str, id: &str| {
            let item = create(tag);
            item.set_id(&format!("leg{id}{k}"));
            col.append_child(&item).unwrap_throw();
        };
        add("strong", "Title");
        add("small", "Unit");
        area.append_child(&node).unwrap_throw();
        col.append_child(&area).unwrap_throw();
        add("output", "Value");
        el("legMaps").append_child(&col).unwrap_throw();
        on(&node, "pointermove", move |e| pointer(k, e, false));
        on(&node, "pointerdown", move |e| pointer(k, e, true));
        on(&node, "keydown", key);
    }
    on(&el("legOverlay"), "click", |_| open());
    on(&el("legClose"), "click", |_| dismiss());
    on(&el("legDialog"), "cancel", |e| {
        e.prevent_default();
        dismiss()
    });
    for (id, heat) in [("legDepth", false), ("legHeat", true)] {
        on(&el(id), "click", move |_| {
            update(|s| {
                s.mode.heat = heat;
                s.refresh()
            })
        });
    }
    on(&el("legLines"), "change", |_| update(Study::refresh));
    for id in ["legAngle", "legPercent", "legFitted"] {
        on(&el(id), "change", |_| update(Study::load))
    }
    on(&el("legRetry"), "click", |_| update(Study::load));
    on(&el("legReset"), "click", |_| {
        update(|s| {
            input("legFitted").set_checked(input("thighFit").checked());
            select("legPercent").set_value(&s.design.to_string());
            s.load()
        })
    });
}
