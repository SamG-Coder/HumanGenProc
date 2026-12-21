//! The assembly agent may inspect counts and change the transient view only.
use serde_json::{Value, json};
use std::f64::consts::PI;

const HAIR_BIT: usize = 25;
use crate::camera::{FOCUS, zoom_limit};
const CONTROLS: [(&str, &str, f64, f64); 4] = [
    ("yaw", "number", -PI, PI),
    ("pitch", "number", -1.5, 1.5),
    ("zoom", "number", 0.5, 16.0),
    (
        "mask",
        "integer",
        1.0,
        ((1u32 << (HAIR_BIT + 1)) - 1) as f64,
    ),
];

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Tool {
    Inspect,
    SetView,
}

impl Tool {
    pub(crate) fn definition(self) -> Value {
        let mut schema = json!({
            "type": "object", "additionalProperties": false,
            "properties": {
                "v": {"type": "integer", "const": 1},
                "project": {"type": "string", "const": "assembly"}
            },
            "required": ["v", "project"]
        });
        match self {
            Self::Inspect => json!({
                "name": "human_inspect",
                "description": "Read layer counts, zero-based visibility bits and camera state for the loaded assembly.",
                "annotations": {"readOnlyHint": true},
                "inputSchema": schema
            }),
            Self::SetView => {
                schema["properties"]["focus"] = json!({"type": "string", "enum": FOCUS});
                for (name, kind, min, max) in CONTROLS {
                    schema["properties"][name] =
                        json!({"type": kind, "minimum": min, "maximum": max});
                    schema["required"].as_array_mut().unwrap().push(json!(name));
                }
                json!({
                    "name": "human_view_set",
                    "description": "Set absolute camera yaw and pitch in radians, zoom multiplier and visibility bitmask. Focus defaults to full. Full, torso and legs support zoom up to 6. Close-ups support zoom up to 16. Use human_inspect for bit assignments. Only the view changes.",
                    "inputSchema": schema
                })
            }
        }
    }

    fn validate(self, input: &Value) -> Result<Option<Value>, Value> {
        let allowed = |key: &str| {
            matches!(key, "v" | "project")
                || self == Self::SetView
                    && (key == "focus" || CONTROLS.iter().any(|(name, ..)| *name == key))
        };
        if !input
            .as_object()
            .is_some_and(|map| map.keys().all(|key| allowed(key)))
        {
            return Err(failure(
                "INVALID_INPUT",
                "Use the advertised fields only.",
                "",
            ));
        }
        if required(input, "v")?.as_f64() != Some(1.0) {
            return Err(failure(
                "INVALID_INPUT",
                "Check the project and version.",
                "/v",
            ));
        }
        if required(input, "project")? != "assembly" {
            return Err(failure(
                "INVALID_INPUT",
                "Check the project and version.",
                "/project",
            ));
        }
        match self {
            Self::Inspect => Ok(None),
            Self::SetView => public_view(input).map(Some),
        }
    }

    /// Reading the input and redrawing the editor can both run browser code.
    /// Recheck the session after each boundary before applying or returning data.
    pub(crate) async fn execute(
        self,
        request: impl FnOnce() -> Option<Value>,
        revoked: impl Fn() -> bool,
        apply: impl AsyncFnOnce(Option<Value>) -> Option<Value>,
    ) -> Value {
        let cancelled = || failure("CANCELLED", "The request or studio session ended.", "");
        let failed = || failure("VIEW_FAILURE", "Check the assembly workspace.", "");
        if revoked() {
            return cancelled();
        }
        let Some(input) = request() else {
            return if revoked() { cancelled() } else { failed() };
        };
        let next = match self.validate(&input) {
            Ok(next) => next,
            Err(error) => return error,
        };
        if revoked() {
            return cancelled();
        }
        let reply = apply(next).await;
        if revoked() {
            return cancelled();
        }
        reply.unwrap_or_else(failed)
    }
}

fn failure(code: &str, message: &str, field: &str) -> Value {
    json!({"ok": false, "error": {"code": code, "message": message, "field": field, "committed": false}})
}

fn required<'a>(input: &'a Value, name: &str) -> Result<&'a Value, Value> {
    input.get(name).ok_or_else(|| {
        failure(
            "INVALID_INPUT",
            "Required field missing.",
            &format!("/{name}"),
        )
    })
}

// Project both requested and current views onto the same validated fields.
// In particular, manual pan offsets never cross the agent boundary.
fn public_view(input: &Value) -> Result<Value, Value> {
    let focus = input.get("focus").map_or(Some("full"), Value::as_str);
    let Some(focus) = focus.filter(|name| FOCUS.contains(name)) else {
        return Err(failure("INVALID_INPUT", "Unknown focus preset.", "/focus"));
    };
    let mut view = json!({"focus": focus});
    for (name, kind, min, max) in CONTROLS {
        let value = required(input, name)?.as_f64();
        if name == "mask" && value.is_some_and(|n| (n as u32 & !crate::camera::AVAILABLE) != 0) {
            return Err(failure(
                "CONTROL_OUT_OF_RANGE",
                "Select only the layers listed by human_inspect.",
                "/mask",
            ));
        }
        if name == "zoom" && value.is_some_and(|n| n > zoom_limit(focus)) {
            return Err(failure(
                "CONTROL_OUT_OF_RANGE",
                "Select a head, mouth, hand or foot close-up for zoom above 6.",
                "/zoom",
            ));
        }
        let Some(n) =
            value.filter(|n| (min..=max).contains(n) && (kind != "integer" || n.fract() == 0.0))
        else {
            return Err(failure(
                "CONTROL_OUT_OF_RANGE",
                &format!("Expected {kind} from {min} to {max}."),
                &format!("/{name}"),
            ));
        };
        view[name] = if kind == "integer" {
            json!(n as u32)
        } else {
            json!(n)
        };
    }
    Ok(view)
}

fn count(value: &Value) -> Option<u64> {
    let n = value.as_f64()?;
    (n.fract() == 0.0 && (0.0..=9_007_199_254_740_991.0).contains(&n)).then_some(n as u64)
}

/// Construct a fresh snapshot. Never forward opaque renderer or inventory data.
pub(crate) fn response(view: &Value, inspect: Option<(&Value, &str)>) -> Option<Value> {
    let view = public_view(view).ok()?;
    let Some((inventory, state)) = inspect else {
        return Some(json!({"ok": true, "view": view}));
    };
    let source = inventory["layers"].as_array()?;
    if source.len() != HAIR_BIT {
        return None;
    }
    let mut layers = Vec::with_capacity(HAIR_BIT);
    for (bit, layer) in source.iter().enumerate() {
        if crate::camera::AVAILABLE & (1 << bit) == 0 {
            continue;
        }
        layers.push(json!({
            "bit": bit, "name": layer["name"].as_str()?,
            "meshes": count(&layer["meshes"])?,
            "vertices": count(&layer["vertices"])?,
            "triangles": count(&layer["triangles"])?,
        }));
    }
    Some(json!({
        "ok": true, "view": view, "state": if state.is_empty() { "rest" } else { state },
        "hairBit": HAIR_BIT, "layers": layers,
        "regions": count(&inventory["regions"])?,
        "strands": count(&inventory["strands"])?,
        "points": count(&inventory["points"])?,
    }))
}

#[cfg(test)]
mod tests {
    use super::{Tool::*, *};
    use crate::camera::{ALL, View};
    use std::{
        future::poll_fn,
        pin::pin,
        task::{Context, Poll, Waker},
    };

    fn completed(future: impl Future<Output = Value>) -> Value {
        let Poll::Ready(value) = pin!(future).poll(&mut Context::from_waker(Waker::noop())) else {
            panic!("Expected an immediate tool response");
        };
        value
    }

    fn command() -> Value {
        json!({"v": 1, "project": "assembly", "focus": "head", "yaw": PI,
            "pitch": -1.5, "zoom": 16, "mask": 1})
    }

    fn inventory() -> Value {
        let layers = (0..25)
            .map(|i| {
                json!({
                    "name": format!("layer {i}"), "meshes": 2, "vertices": 6, "triangles": 2,
                    "buffer": [0, 1, 2],
                })
            })
            .collect::<Vec<_>>();
        json!({"regions": 22, "strands": 204380, "points": 1433542, "layers": layers, "path": "private"})
    }

    #[test]
    fn advertise_only_inspect_and_absolute_camera_controls() {
        let read = Inspect.definition();
        let edit = SetView.definition();
        assert_eq!(read["name"], "human_inspect");
        assert_eq!(read["annotations"]["readOnlyHint"], true);
        assert_eq!(read["inputSchema"]["required"], json!(["v", "project"]));
        assert_eq!(edit["name"], "human_view_set");
        assert!(edit.get("annotations").is_none());
        assert_eq!(
            edit["inputSchema"]["required"],
            json!(["v", "project", "yaw", "pitch", "zoom", "mask"])
        );
        assert_eq!(
            edit["inputSchema"]["properties"]["mask"]["maximum"],
            json!(ALL as f64)
        );
        for tool in [read, edit] {
            assert_eq!(tool["inputSchema"]["additionalProperties"], false);
        }
        assert_eq!(
            Inspect.validate(&json!({"v": 1, "project": "assembly"})),
            Ok(None)
        );
    }

    #[test]
    fn camera_boundaries_defaults_and_echo() {
        let view = SetView.validate(&command()).unwrap().unwrap();
        let camera: View = serde_json::from_value(view.clone()).unwrap();
        assert_eq!(camera.mask, 1);
        assert_eq!(camera.zoom, 16.0);
        assert_eq!(response(&view, None), Some(json!({"ok":true, "view":view})));
        let mut input = json!({"v": 1.0, "project": "assembly", "yaw": -PI, "pitch": 1.5, "zoom": 0.5, "mask": ALL});
        let view = SetView.validate(&input).unwrap().unwrap();
        assert_eq!(view["focus"], "full");
        assert_eq!(view["mask"], ALL);
        input["zoom"] = json!(6.0);
        assert!(SetView.validate(&input).is_ok());
        input["zoom"] = json!(6.001);
        assert_eq!(
            SetView.validate(&input).unwrap_err()["error"]["field"],
            "/zoom"
        );
    }

    #[test]
    fn reject_unknown_fields_bad_controls_and_other_projects() {
        for (key, invalid) in [
            ("yaw", json!(f64::NAN)),
            ("yaw", json!(-4)),
            ("pitch", json!(1.51)),
            ("mask", json!(0)),
            ("mask", json!(ALL + 1)),
            ("mask", json!(1.1)),
            ("zoom", json!(0.49)),
            ("zoom", json!(16.1)),
            ("zoom", json!(f64::INFINITY)),
            ("zoom", json!("1")),
            ("focus", json!("legs")),
            ("focus", json!("unknown")),
            ("focus", Value::Null),
            ("cover", json!(false)),
            ("project", json!("chin")),
            ("panX", json!(0)),
            ("v", json!("1")),
        ] {
            let mut input = command();
            input[key] = invalid;
            let result = SetView.validate(&input).unwrap_err();
            assert_eq!(result["ok"], false);
            assert_eq!(result["error"]["committed"], false);
        }
        for input in [
            Value::Null,
            json!([]),
            json!({"v":1, "project":"assembly", "raw":true}),
        ] {
            assert_eq!(
                Inspect.validate(&input).unwrap_err()["error"]["code"],
                "INVALID_INPUT"
            );
        }
        let mut input = command();
        input.as_object_mut().unwrap().remove("pitch");
        assert_eq!(
            SetView.validate(&input),
            Err(failure(
                "INVALID_INPUT",
                "Required field missing.",
                "/pitch"
            ))
        );
    }

    #[test]
    fn inspection_returns_fresh_scalar_snapshots_and_live_state() {
        let mut view = command();
        view["panX"] = json!(0.2);
        let inventory = inventory();
        let mut result = response(&view, Some((&inventory, ""))).unwrap();
        assert_eq!(result["state"], "rest");
        assert_eq!(result["hairBit"], 25);
        assert_eq!(
            result["layers"][24],
            json!({"bit":24, "name":"layer 24", "meshes":2, "vertices":6, "triangles":2})
        );
        assert!(result.get("path").is_none());
        assert!(result["view"].get("panX").is_none());
        assert!(result["view"].get("project").is_none());
        result["layers"] = json!([]);
        let next = response(&view, Some((&inventory, "eyes/left"))).unwrap();
        assert_eq!(next["layers"].as_array().unwrap().len(), 25);
        assert_eq!(next["state"], "eyes/left");
    }

    #[test]
    fn invalid_assembly_or_camera_prevents_inspection() {
        let mut data = inventory();
        for n in [json!(-1), json!(0.5), json!(1u64 << 53), json!("1")] {
            data["layers"][0]["vertices"] = n;
            assert!(response(&command(), Some((&data, ""))).is_none());
        }
        let mut data = inventory();
        assert!(response(&json!({}), Some((&data, ""))).is_none());
        data["layers"].as_array_mut().unwrap().pop();
        assert!(response(&command(), Some((&data, ""))).is_none());
        let mut data = inventory();
        data["strands"] = Value::Null;
        assert!(response(&command(), Some((&data, ""))).is_none());
    }

    #[test]
    fn cancelled_or_invalid_requests_never_reach_the_editor() {
        let unexpected = async |_| panic!("unexpected editor access");
        let cancelled =
            completed(SetView.execute(|| panic!("unexpected clone"), || true, unexpected));
        assert_eq!(cancelled["error"]["code"], "CANCELLED");
        let ended = std::cell::Cell::new(false);
        let reading = completed(SetView.execute(
            || {
                ended.set(true);
                Some(command())
            },
            || ended.get(),
            unexpected,
        ));
        assert_eq!(reading, cancelled);
        let invalid = completed(Inspect.execute(|| Some(command()), || false, unexpected));
        assert_eq!(invalid["error"]["code"], "INVALID_INPUT");
    }

    #[test]
    fn hide_draw_failures_and_discard_replies_after_lock() {
        let failed = completed(SetView.execute(|| Some(command()), || false, async |_| None));
        assert_eq!(
            failed,
            failure("VIEW_FAILURE", "Check the assembly workspace.", "")
        );
        let ended = std::cell::Cell::new(false);
        let mut pending = pin!(SetView.execute(
            || Some(command()),
            || ended.get(),
            async |next| {
                poll_fn(|_| {
                    if ended.get() {
                        Poll::Ready(())
                    } else {
                        Poll::Pending
                    }
                })
                .await;
                response(&next.unwrap(), None)
            },
        ));
        assert!(
            pending
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_pending()
        );
        ended.set(true);
        let locked = completed(pending);
        assert_eq!(locked["error"]["code"], "CANCELLED");
        assert!(locked.get("view").is_none());
    }
}
