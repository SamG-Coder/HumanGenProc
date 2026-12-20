//! Browser bindings shared by the static inspector. Event listeners are
//! installed once per document and never capture a model or a GPU device.
use wasm_bindgen::prelude::*;
use web_sys::{
    Document, Event, EventTarget, HtmlElement, HtmlInputElement, HtmlSelectElement, Window,
};

pub(super) fn window() -> Window {
    web_sys::window().unwrap_throw()
}
pub(super) fn document() -> Document {
    window().document().unwrap_throw()
}
pub(super) fn el(id: &str) -> HtmlElement {
    document()
        .get_element_by_id(id)
        .unwrap_or_else(|| wasm_bindgen::throw_str(&format!("Missing studio element {id}")))
        .unchecked_into()
}
pub(super) fn input(id: &str) -> HtmlInputElement {
    el(id).unchecked_into()
}
pub(super) fn select(id: &str) -> HtmlSelectElement {
    el(id).unchecked_into()
}
pub(super) fn create(tag: &str) -> HtmlElement {
    document()
        .create_element(tag)
        .unwrap_throw()
        .unchecked_into()
}
pub(super) fn text(id: &str, value: &str) {
    el(id).set_text_content(Some(value));
}
pub(super) fn count(n: u64) -> String {
    let plain = n.to_string();
    let mut out = String::with_capacity(plain.len() + plain.len() / 3);
    for (i, c) in plain.char_indices() {
        if i > 0 && (plain.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub(super) fn on(target: &EventTarget, kind: &str, f: impl FnMut(Event) + 'static) {
    let handler = Closure::wrap(Box::new(f) as Box<dyn FnMut(Event)>);
    target
        .add_event_listener_with_callback(kind, handler.as_ref().unchecked_ref())
        .unwrap_throw();
    handler.forget();
}
