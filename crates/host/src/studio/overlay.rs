//! Compare the current protected frame with a locally decoded portrait.
//! Only read back pixels when a difference view is active.
use super::{dom::*, request_draw};
use std::cell::{Cell, RefCell};
use wasm_bindgen::{Clamped, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageBitmap, ImageData};

thread_local! {
    static PORTRAIT:RefCell<Option<ImageBitmap>>=const{RefCell::new(None)};
    static REVISION:Cell<u32>=const{Cell::new(0)};
}
const ALIGN: [(&str, &str, i32, i32, i32); 5] = [
    ("compareAlpha", "Opacity", 0, 100, 55),
    ("compareScale", "Scale", 10, 500, 100),
    ("compareX", "Horizontal", -300, 300, 0),
    ("compareY", "Vertical", -300, 300, 0),
    ("compareRoll", "Rotation", -180, 180, 0),
];

fn replace(image: Option<ImageBitmap>) {
    if let Some(old) = PORTRAIT.replace(image) {
        old.close();
    }
    el("headMap").set_hidden(true);
}
fn reset() {
    for (id, _, _, _, value) in ALIGN {
        input(id).set_value_as_number(value.into());
        text(&format!("{id}Out"), &value.to_string());
    }
    request_draw();
}
pub(super) fn bind() {
    for (id, title, min, max, value) in ALIGN {
        let row = create("label");
        row.set_class_name("morph");
        row.set_text_content(Some(title));
        let slider = create("input");
        slider.set_id(id);
        slider.set_attribute("type", "range").unwrap_throw();
        for (key, v) in [("min", min), ("max", max), ("value", value)] {
            slider.set_attribute(key, &v.to_string()).unwrap_throw();
        }
        let out = create("output");
        out.set_id(&format!("{id}Out"));
        out.set_text_content(Some(&value.to_string()));
        row.append_child(&slider).unwrap_throw();
        row.append_child(&out).unwrap_throw();
        el("alignment").append_child(&row).unwrap_throw();
        on(&slider, "input", move |_| {
            text(&format!("{id}Out"), &input(id).value());
            request_draw();
        });
    }
    on(&el("compareReset"), "click", |_| reset());
    on(&el("compareClear"), "click", |_| {
        REVISION.set(REVISION.get().wrapping_add(1));
        replace(None);
        input("compareFile").set_value("");
        text("compareResult", "Choose a local portrait to compare.");
        reset();
    });
    on(&el("compareMode"), "change", |_| request_draw());
    on(&el("compareFile"), "change", |_| {
        let Some(file) = input("compareFile").files().and_then(|f| f.get(0)) else {
            return;
        };
        let revision = REVISION.get().wrapping_add(1);
        REVISION.set(revision);
        replace(None);
        if file.size() > 32. * 1024. * 1024. {
            text("compareResult", "Choose an image smaller than 32 MiB.");
            return;
        }
        text("compareResult", "Reading portrait...");
        spawn_local(async move {
            let decoded = async {
                JsFuture::from(window().create_image_bitmap_with_blob(&file)?)
                    .await?
                    .dyn_into::<ImageBitmap>()
            }
            .await;
            if REVISION.get() != revision {
                if let Ok(image) = decoded {
                    image.close();
                }
                return;
            }
            match decoded {
                Ok(image) => {
                    replace(Some(image));
                    select("compareMode").set_selected_index(0);
                    el("inspectFace").click();
                    reset();
                }
                Err(_) => text(
                    "compareResult",
                    "Unable to decode portrait. Try PNG, JPEG or WebP.",
                ),
            }
        });
    });
}

pub(super) fn update() {
    PORTRAIT.with_borrow(|image| {
        if let Some(image) = image
            && draw(image).is_err()
        {
            el("headMap").set_hidden(true);
            text(
                "compareResult",
                "Comparison unavailable. Try a different image.",
            );
        }
    });
}
fn draw(image: &ImageBitmap) -> Result<(), JsValue> {
    let mode = select("compareMode").selected_index();
    let canvas: HtmlCanvasElement = el("headMap").unchecked_into();
    canvas.set_hidden(mode == 3);
    if mode == 3 {
        text("compareResult", "Reference hidden.");
        return Ok(());
    }
    let ctx: CanvasRenderingContext2d = canvas.get_context("2d")?.ok_or("2d")?.dyn_into()?;
    let (w, h) = (f64::from(canvas.width()), f64::from(canvas.height()));
    let [opacity, zoom, x, y, angle] = ALIGN.map(|(id, ..)| input(id).value_as_number());
    let scale = h * zoom / 100. / f64::from(image.height());
    let (iw, ih) = (
        f64::from(image.width()) * scale,
        f64::from(image.height()) * scale,
    );
    ctx.clear_rect(0., 0., w, h);
    ctx.save();
    ctx.translate(w * (0.5 + x / 100.), h * (0.5 + y / 100.))?;
    ctx.rotate(angle.to_radians())?;
    ctx.set_global_alpha(if mode == 0 { opacity / 100. } else { 1. });
    let result = ctx.draw_image_with_image_bitmap_and_dw_and_dh(image, -iw / 2., -ih / 2., iw, ih);
    ctx.restore();
    result?;
    if mode == 0 {
        text("compareResult", "Align the eyes and chin before comparing.");
        return Ok(());
    }
    let reference = ctx.get_image_data(0., 0., w, h)?.data();
    if !reference.chunks_exact(4).any(|p| p[3] != 0) {
        text("compareResult", "Reference outside view. Reset alignment.");
        return Ok(());
    }
    let source: HtmlCanvasElement = el("viewport").unchecked_into();
    ctx.clear_rect(0., 0., w, h);
    ctx.draw_image_with_html_canvas_element_and_dw_and_dh(&source, 0., 0., w, h)?;
    let model = ctx.get_image_data(0., 0., w, h)?.data();
    let (mut pixels, error) =
        crate::head_compare::compare(&model, &reference, w as usize, h as usize, mode == 2);
    for (px, r) in pixels.chunks_exact_mut(4).zip(reference.chunks_exact(4)) {
        px[3] = (f64::from(r[3]) * opacity / 100.).round() as u8;
    }
    ctx.put_image_data(
        &ImageData::new_with_u8_clamped_array_and_sh(
            Clamped(&pixels),
            canvas.width(),
            canvas.height(),
        )?,
        0.,
        0.,
    )?;
    let legend = if mode == 2 {
        "edges unmatched. Cyan = reference, orange = model, grey = shared."
    } else {
        "mean RGB difference. Black = close, yellow to white = large difference."
    };
    text("compareResult", &format!("{:.1}% {legend}", 100. * error));
    Ok(())
}
