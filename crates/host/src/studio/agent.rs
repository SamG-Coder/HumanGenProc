//! Optional WebMCP support. A single unlocked session owns both registrations.
use super::{
    dom::{document, text, window},
    stream, with_editor,
};
use crate::{
    agent::{Tool, response},
    camera::View,
};
use js_sys::{Array, Function, JSON, Object, Promise, Reflect};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, future_to_promise, spawn_local};
use web_sys::{AbortController, AbortSignal};

thread_local! {
    static SESSION: RefCell<Option<AbortController>> = const { RefCell::new(None) };
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_name = structuredClone)]
    fn structured_clone(input: &JsValue) -> Result<JsValue, JsValue>;
}

fn get(object: &JsValue, key: &str) -> Result<JsValue, JsValue> {
    Reflect::get(object, &key.into())
}

fn request(input: &JsValue) -> Result<Value, JsValue> {
    let input = structured_clone(input)?;
    if !input.is_object() || Array::is_array(&input) {
        return Ok(Value::Null);
    }
    // Preserve all own keys, including undefined values that JSON.stringify
    // would discard. Only numbers and strings can ever be valid arguments.
    let mut request = json!({});
    for key in Object::keys(input.unchecked_ref::<Object>()) {
        let value = Reflect::get(&input, &key)?;
        let key = key.as_string().ok_or(JsValue::NULL)?;
        request[key] = match value.as_f64() {
            Some(n) => json!(n),
            None => json!(value.as_string()),
        };
    }
    Ok(request)
}

fn snapshot(inspect: bool) -> Option<Value> {
    with_editor(|editor| {
        let view = serde_json::to_value(&editor.view).ok()?;
        response(&view, inspect.then_some((&editor.inventory, &editor.key)))
    })
    .flatten()
}

fn aborted(options: &JsValue) -> bool {
    options.is_object()
        && get(options, "signal").map_or(true, |signal| {
            signal.is_object() && get(&signal, "aborted").map_or(true, |v| v.is_truthy())
        })
}

fn descriptor(tool: Tool, session: AbortSignal, ready: Rc<Cell<bool>>) -> Result<JsValue, JsValue> {
    let descriptor = JSON::parse(&tool.definition().to_string())?;
    let callback = Closure::<dyn Fn(JsValue, JsValue) -> Promise>::new(move |input, options| {
        let ready = ready.clone();
        let session = session.clone();
        future_to_promise(async move {
            let revoked = || !ready.get() || aborted(&options) || session.aborted();
            let reply = tool
                .execute(
                    || request(&input).ok(),
                    revoked,
                    async |next| {
                        if let Some(value) = next {
                            let view: View = serde_json::from_value(value).ok()?;
                            if !stream::set_view(view, revoked).await {
                                return None;
                            }
                        }
                        snapshot(tool == Tool::Inspect)
                    },
                )
                .await;
            JSON::parse(&reply.to_string())
        })
    });
    // The browser may retain a function after unregistering it. Let JS own
    // its lifetime so old callers receive CANCELLED even after a new unlock.
    Reflect::set(&descriptor, &"execute".into(), &callback.into_js_value())?;
    Ok(descriptor)
}

async fn install(session: &AbortSignal, ready: &Rc<Cell<bool>>) -> Result<(), JsValue> {
    let window = window();
    if session.aborted() || !window.is_secure_context() || window.top()?.as_ref() != Some(&window) {
        return Err(JsValue::NULL);
    }
    let api = get(&document(), "modelContext")?;
    let register: Function = get(&api, "registerTool")?.dyn_into()?;
    snapshot(true).ok_or(JsValue::NULL)?;
    let options = Object::new();
    Reflect::set(&options, &"signal".into(), session)?;
    let tools = [
        descriptor(Tool::Inspect, session.clone(), ready.clone())?,
        descriptor(Tool::SetView, session.clone(), ready.clone())?,
    ];
    let registrations = Array::new();
    for tool in tools {
        if session.aborted() {
            break;
        }
        let result = register
            .call2(&api, &tool, &options)
            .unwrap_or_else(|error| Promise::reject(&error).into());
        registrations.push(&result);
    }
    let registered = Promise::all(&registrations);
    let wait = get(&api, "waitForToolsUntil").and_then(|wait| {
        if !wait.is_null_or_undefined() {
            wait.dyn_into::<Function>()?.call1(&api, &registered)?;
        }
        Ok(())
    });
    // Consume asynchronous failures even if the optional wait hook threw.
    JsFuture::from(registered).await?;
    wait
}

pub(super) fn register() {
    if SESSION.with_borrow(Option::is_some) {
        return;
    }
    let Ok(controller) = AbortController::new() else {
        text("agent", "WebMCP unavailable");
        return;
    };
    SESSION.set(Some(controller.clone()));
    text("agent", "WebMCP pending");
    spawn_local(async move {
        let session = controller.signal();
        let ready = Rc::new(Cell::new(false));
        let installed = install(&session, &ready).await;
        if session.aborted() {
            return;
        }
        if installed.is_ok() {
            ready.set(true);
            text("agent", "WebMCP ready");
        } else {
            text("agent", "WebMCP unavailable");
            controller.abort();
        }
    });
}

pub(super) fn dispose() {
    if let Some(controller) = SESSION.take() {
        controller.abort();
    }
}
