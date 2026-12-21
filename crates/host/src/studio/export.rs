//! Local studio downloads. Only viewport images read the protected canvas.
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Png,
    WebP,
    Json,
    Csv,
    Glb,
}

impl Format {
    fn parse(extension: &str) -> Option<Self> {
        match extension {
            "png" => Some(Self::Png),
            "webp" => Some(Self::WebP),
            "json" => Some(Self::Json),
            "csv" => Some(Self::Csv),
            "glb" => Some(Self::Glb),
            _ => None,
        }
    }

    fn file(self) -> (&'static str, &'static str) {
        match self {
            Self::Png => ("HumanGenProc-viewport.png", "image/png"),
            Self::WebP => ("HumanGenProc-viewport.webp", "image/webp"),
            Self::Json => ("HumanGenProc-character.json", "application/json"),
            Self::Csv => ("HumanGenProc-layers.csv", "text/csv;charset=utf-8"),
            Self::Glb => ("HumanGenProc-reference-rig.glb", "model/gltf-binary"),
        }
    }

    fn accepts(self, size: f64, mime: &str) -> bool {
        // Unsupported canvas encodings can silently produce PNG.
        size > 0. && mime == self.file().1
    }
}

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.;

fn layer_csv(inventory: &Value) -> Result<Vec<u8>, &'static str> {
    const INVALID: &str = "Invalid inventory";
    let count = |n: &Value| {
        n.as_f64()
            .filter(|v| (0.0..=MAX_SAFE_INTEGER).contains(v) && v.fract() == 0.)
            .map(|v| v as u64)
            .ok_or(INVALID)
    };
    let mut csv = String::from("layer,meshes,vertices,triangles,regions,strands,points\r\n");
    for (i, layer) in inventory["layers"]
        .as_array()
        .ok_or(INVALID)?
        .iter()
        .enumerate()
    {
        if i >= 25 {
            return Err(INVALID);
        }
        if crate::camera::AVAILABLE & (1 << i) == 0 {
            continue;
        }
        let name = layer["name"].as_str().ok_or(INVALID)?;
        csv.push('"');
        // Keep spreadsheet programs from treating a layer label as a formula.
        if name
            .trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
            .starts_with(['=', '+', '@', '-'])
        {
            csv.push('\'');
        }
        csv.push_str(&name.replace('"', "\"\""));
        csv.push_str(&format!(
            "\",{},{},{},0,0,0\r\n",
            count(&layer["meshes"])?,
            count(&layer["vertices"])?,
            count(&layer["triangles"])?,
        ));
    }
    csv.push_str(&format!(
        "\"Hair\",0,0,0,{},{},{}\r\n",
        count(&inventory["regions"])?,
        count(&inventory["strands"])?,
        count(&inventory["points"])?,
    ));
    Ok(csv.into_bytes())
}

// Browser recipes write integral control values as integers, including -0.
fn normalize_numbers(value: &mut Value) {
    match value {
        Value::Object(map) => map.values_mut().for_each(normalize_numbers),
        Value::Array(items) => items.iter_mut().for_each(normalize_numbers),
        Value::Number(n) if n.is_f64() => {
            if let Some(v) = n
                .as_f64()
                .filter(|v| v.abs() <= MAX_SAFE_INTEGER && v.fract() == 0.)
            {
                *value = Value::from(v as i64);
            }
        }
        _ => {}
    }
}

fn character_json(mut snapshot: Value) -> Result<Vec<u8>, &'static str> {
    let mut recipe = json!({});
    for key in [
        "version", "seed", "state", "view", "detail", "groom", "controls",
    ] {
        recipe[key] = snapshot.get_mut(key).ok_or("Incomplete recipe")?.take();
    }
    normalize_numbers(&mut recipe);
    let mut bytes = serde_json::to_vec_pretty(&recipe).map_err(|_| "Invalid recipe")?;
    bytes.push(b'\n');
    Ok(bytes)
}

#[cfg(target_arch = "wasm32")]
pub(super) use browser::bind;

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::super::{
        dom::{document, el, on, window},
        with_editor,
    };
    use super::{Format, character_json, layer_csv};
    use crate::rig_export;
    use js_sys::{Array, Uint8Array};
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use web_sys::{
        Blob, BlobPropertyBag, HtmlAnchorElement, HtmlButtonElement, HtmlCanvasElement,
        KeyboardEvent, Node, Url,
    };

    fn show(open: bool) {
        let panel = el("exportFiles");
        panel.set_hidden(!open);
        let _ =
            el("exportToggle").set_attribute("aria-expanded", if open { "true" } else { "false" });
        if open {
            let _ = panel.style().set_property("right", "0px");
            let right = (panel.get_bounding_client_rect().left() - 8.).min(0.);
            let _ = panel.style().set_property("right", &format!("{right}px"));
        }
    }

    fn close() {
        if !el("exportFiles").hidden() {
            show(false);
            let _ = el("exportToggle").focus();
        }
    }

    fn actions() -> impl Iterator<Item = HtmlButtonElement> {
        let buttons = el("exportFiles")
            .query_selector_all("button[data-format]")
            .unwrap();
        (0..buttons.length()).filter_map(move |i| buttons.item(i)?.dyn_into().ok())
    }

    fn status(message: &str, busy: bool) {
        if let Ok(Some(label)) = el("exportFiles").query_selector("p[role=status]") {
            label.set_text_content(Some(message));
        }
        for button in actions() {
            button.set_disabled(busy);
        }
    }

    fn download(blob: &Blob, name: &str) -> Result<(), JsValue> {
        let link: HtmlAnchorElement = document().create_element("a")?.dyn_into()?;
        link.set_download(name);
        let url = Url::create_object_url_with_blob(blob)?;
        link.set_href(&url);
        let revoke = Closure::once(move || {
            let _ = Url::revoke_object_url(&url);
        })
        .into_js_value();
        if let Err(err) = window()
            .set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 60_000)
        {
            let _ = Url::revoke_object_url(&link.href());
            return Err(err);
        }
        link.click();
        Ok(())
    }

    fn finish(id: u32, format: Format, blob: Option<Blob>) {
        // The browser may finish encoding after a detail switch or a lock.
        let document = document();
        let Some(panel) = document.get_element_by_id("exportFiles") else {
            return;
        };
        if !document
            .get_element_by_id("exportMenu")
            .is_some_and(|menu| menu.contains(Some(&panel)))
        {
            return;
        }
        if with_editor(|editor| editor.id) != Some(id)
            || !document
                .get_element_by_id("viewport")
                .is_some_and(|v| v.is_instance_of::<HtmlCanvasElement>())
        {
            status("", false);
            return;
        }
        if blob.is_some_and(|blob| {
            format.accepts(blob.size(), &blob.type_()) && download(&blob, format.file().0).is_ok()
        }) {
            status("", false);
            close();
        } else if format == Format::WebP {
            status("WebP failed. Try PNG.", false);
        } else {
            status("Export failed. Please retry.", false);
        }
    }

    fn start(id: u32, format: Format) -> Result<(), JsValue> {
        let (_, mime) = format.file();
        let bytes = match format {
            Format::Png | Format::WebP => {
                let canvas: HtmlCanvasElement = document()
                    .get_element_by_id("viewport")
                    .ok_or("No active viewport")?
                    .dyn_into()?;
                let done = Closure::once(move |blob: Option<Blob>| finish(id, format, blob))
                    .into_js_value();
                // Begin capture before the browser presents this protected WebGPU frame.
                with_editor(|editor| editor.draw()).ok_or("No active editor")??;
                return canvas.to_blob_with_type_and_encoder_options(
                    done.unchecked_ref(),
                    mime,
                    &JsValue::from_f64(0.95),
                );
            }
            Format::Json => {
                let snapshot =
                    with_editor(|editor| editor.snapshot()).ok_or("No active editor")??;
                character_json(snapshot)?
            }
            Format::Csv => {
                with_editor(|editor| layer_csv(&editor.inventory)).ok_or("No active editor")??
            }
            Format::Glb if cfg!(feature = "public-alpha") => {
                let link: HtmlAnchorElement = document().create_element("a")?.dyn_into()?;
                link.set_download("HumanGenProc-rest-rig.glb");
                link.set_href("./assets/rig.glb");
                link.click();
                status("", false);
                close();
                return Ok(());
            }
            Format::Glb => rig_export::glb()?,
        };
        let parts = Array::of1(&Uint8Array::from(bytes.as_slice()));
        let options = BlobPropertyBag::new();
        options.set_type(mime);
        let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options)?;
        finish(id, format, Some(blob));
        Ok(())
    }

    pub(crate) fn bind() {
        on(&el("exportToggle"), "click", |_| {
            show(el("exportFiles").hidden())
        });
        for event in ["pointerdown", "focusin"] {
            on(&document(), event, |event| {
                let target = event.target().and_then(|t| t.dyn_into::<Node>().ok());
                if !el("exportFiles").hidden() && !el("exportMenu").contains(target.as_ref()) {
                    show(false);
                }
            });
        }
        on(&el("exportMenu"), "keydown", |event| {
            if event
                .dyn_ref::<KeyboardEvent>()
                .is_some_and(|e| e.key() == "Escape")
            {
                close();
            }
        });
        for button in actions() {
            let Some(format) = button
                .get_attribute("data-format")
                .and_then(|ext| Format::parse(&ext))
            else {
                continue;
            };
            on(&button, "click", move |_| {
                let Some(id) = with_editor(|editor| editor.id) else {
                    return;
                };
                status("Preparing download…", true);
                if start(id, format).is_err() {
                    finish(id, format, None);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inventory() -> Value {
        json!({
            "layers": [{"name": "T01 \"A\", B", "meshes": 2, "vertices": 10, "triangles": 5, "positions": [9]}],
            "regions": 22, "strands": 204380, "points": 1433542
        })
    }

    #[test]
    fn csv_exports_only_quoted_labels_and_safe_counts() {
        let mut data = inventory();
        assert_eq!(
            layer_csv(&data).unwrap(),
            concat!(
                "layer,meshes,vertices,triangles,regions,strands,points\r\n",
                "\"T01 \"\"A\"\", B\",2,10,5,0,0,0\r\n",
                "\"Hair\",0,0,0,22,204380,1433542\r\n",
            )
            .as_bytes()
        );
        for label in ["=1+1", "\t@name", "  +2", "\u{feff}-5"] {
            data["layers"][0]["name"] = json!(label);
            let csv = String::from_utf8(layer_csv(&data).unwrap()).unwrap();
            assert!(csv.contains(&format!("\"'{label}\"")));
        }
        for invalid in [
            json!([12]),
            json!(-1),
            json!(1.2),
            json!(9_007_199_254_740_992_u64),
        ] {
            data["strands"] = invalid;
            assert_eq!(layer_csv(&data).unwrap_err(), "Invalid inventory");
        }
    }

    #[test]
    fn character_recipe_preserves_null_seed_and_excludes_geometry() {
        let data = json!({
            "version": 1, "state": "", "seed": null, "view": {"yaw": -0.0}, "detail": "full",
            "groom": {"cuts": [["Hair", 0.0]]}, "controls": {"speed": 0.5}, "positions": [9]
        });
        let bytes = character_json(data).unwrap();
        assert!(bytes.starts_with(b"{\n  \"version\": 1,\n  \"seed\": null,"));
        assert!(bytes.ends_with(b"}\n"));
        let parsed: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            parsed,
            json!({
                "version": 1, "seed": null, "state": "", "view": {"yaw": 0}, "detail": "full",
                "groom": {"cuts": [["Hair", 0]]}, "controls": {"speed": 0.5}
            })
        );
        assert!(character_json(json!({})).is_err());
    }

    #[test]
    fn rejects_unknown_formats_empty_images_and_webp_fallback() {
        assert_eq!(Format::parse("obj"), None);
        assert!(Format::Png.accepts(1., "image/png"));
        assert!(Format::WebP.accepts(1., "image/webp"));
        assert!(!Format::WebP.accepts(0., "image/webp"));
        assert!(!Format::WebP.accepts(1., "image/png"));
    }
}
