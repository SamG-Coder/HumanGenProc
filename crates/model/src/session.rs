use crate::Patch;
use serde_json::{Value, json};
use std::collections::{BTreeSet, VecDeque};

const UNDO_DEPTH: usize = 16;
const RETRIES: usize = 32;
const SESSION_LIMIT: usize = 65_536;
const REGION: &str = "beard.chin";

struct Preview {
    token: String,
    patch: Patch,
    cap: f64,
    ids: Vec<u32>,
}

struct Receipt {
    tool: String,
    request: Value,
    response: Value,
}

/// Each Session belongs to one unlocked host. Hosts must revoke it on lock.
/// Only scalar caps are needed for undo because M1 supports trim alone.
pub struct Session {
    original: Patch,
    current: Patch,
    cap: Option<f64>,
    undo: VecDeque<Option<f64>>,
    revision: u64,
    preview: Option<Preview>,
    receipts: VecDeque<Receipt>,
    used: BTreeSet<String>,
}

type Failure = (&'static str, &'static str, &'static str);

fn fields(input: &Value, extra: &[&str]) -> Result<(), Failure> {
    let Some(map) = input.as_object() else {
        return Err(("INVALID_INPUT", "", "Expected an object."));
    };
    if map.keys().any(|k| {
        !matches!(k.as_str(), "project" | "v" | "revision" | "requestId")
            && !extra.contains(&k.as_str())
    }) {
        return Err(("INVALID_INPUT", "", "Remove unknown fields."));
    }
    Ok(())
}

impl Session {
    pub fn new(patch: Patch) -> Result<Self, String> {
        patch.validate()?;
        Ok(Self {
            current: patch.clone(),
            original: patch,
            cap: None,
            undo: Default::default(),
            revision: 0,
            preview: None,
            receipts: Default::default(),
            used: Default::default(),
        })
    }

    pub fn visible(&self) -> &Patch {
        self.preview.as_ref().map_or(&self.current, |p| &p.patch)
    }

    fn summary(&self) -> Value {
        let strands = &self.visible().strands;
        let mut total = 0.;
        let mut max = 0_f64;
        for s in strands {
            let length = s.length_mm();
            total += length;
            max = max.max(length);
        }
        json!({"ok":true,"revision":self.revision,"preview":self.preview.as_ref().map(|p|&p.token),
            "strandCount":strands.len(),"canUndo":!self.undo.is_empty() && self.preview.is_none(),
            "maxLengthMm":max,"meanLengthMm":total/strands.len() as f64,
            "changedCount":self.preview.as_ref().map_or(0,|p|p.ids.len())})
    }

    /// Approval must come from a host decision bound to this exact payload.
    /// Never deserialize it from an agent's request.
    pub fn dispatch(&mut self, tool: &str, input: Value, approved: bool) -> Value {
        match self.run(tool, input, approved) {
            Ok(response) => response,
            Err((code, field, message)) => json!({"ok":false,"revision":self.revision,
                "error":{"code":code,"field":field,"message":message,"committed":false}}),
        }
    }

    fn run(&mut self, tool: &str, input: Value, approved: bool) -> Result<Value, Failure> {
        if input["v"] != 1 {
            return Err(("INVALID_INPUT", "/v", "Use protocol version 1."));
        }
        if input["project"] != "chin" {
            return Err(("INVALID_PROJECT", "/project", "Select the active project."));
        }
        if tool == "human_inspect" {
            fields(&input, &[])?;
            if input.get("revision").is_some() || input.get("requestId").is_some() {
                return Err(("INVALID_INPUT", "", "Use v and project only."));
            }
            let mut out = self.summary();
            out["regions"] = json!([REGION]);
            out["operations"] = json!(["trim"]);
            out["limits"] = json!({"maxLengthMm":[0,50],"operations":1,"undoDepth":UNDO_DEPTH,
                "retryWindow":RETRIES,"remainingMutations":SESSION_LIMIT-self.used.len()});
            return Ok(out);
        }
        match tool {
            "human_groom_edit" => fields(&input, &["operations"])?,
            "human_preview_apply" | "human_preview_cancel" => fields(&input, &["preview"])?,
            "human_undo" => fields(&input, &[])?,
            _ => return Err(("UNKNOWN_TOOL", "", "Inspect available tools.")),
        }
        if matches!(tool, "human_preview_apply" | "human_undo") && !approved {
            return Err((
                "APPROVAL_REQUIRED",
                "",
                "Ask the user to review this change.",
            ));
        }
        let id = input["requestId"].as_str().unwrap_or_default();
        if !(1..=64).contains(&id.len())
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._:-".contains(&c))
        {
            return Err((
                "INVALID_INPUT",
                "/requestId",
                "Provide a short ASCII request ID.",
            ));
        }
        if self.used.contains(id) {
            let receipt = self
                .receipts
                .iter()
                .find(|r| r.request["requestId"] == id)
                .ok_or((
                    "REQUEST_EXPIRED",
                    "/requestId",
                    "Inspect current state and preview again.",
                ))?;
            if receipt.tool != tool || receipt.request != input {
                return Err((
                    "REQUEST_ID_REUSED",
                    "/requestId",
                    "Use a new request ID for changed input.",
                ));
            }
            return Ok(receipt.response.clone());
        }
        if self.used.len() >= SESSION_LIMIT {
            return Err(("SESSION_LIMIT", "", "Open a new session."));
        }
        if input["revision"].as_u64() != Some(self.revision) {
            return Err((
                "STALE_REVISION",
                "/revision",
                "Inspect current state and preview again.",
            ));
        }
        let response = match tool {
            "human_groom_edit" => self.edit(&input)?,
            "human_undo" => self.undo()?,
            _ => self.resolve(&input, tool == "human_preview_apply")?,
        };
        self.used.insert(id.to_owned());
        if self.receipts.len() == RETRIES {
            self.receipts.pop_front();
        }
        self.receipts.push_back(Receipt {
            tool: tool.to_owned(),
            request: input,
            response: response.clone(),
        });
        Ok(response)
    }

    fn clipped(&self, cap: Option<f64>) -> Patch {
        let mut patch = self.original.clone();
        if let Some(length) = cap {
            for s in &mut patch.strands {
                s.trim(length);
            }
        }
        patch
    }

    fn edit(&mut self, input: &Value) -> Result<Value, Failure> {
        let Some([op]) = input["operations"].as_array().map(Vec::as_slice) else {
            return Err(("INVALID_INPUT", "/operations", "Supply one trim operation."));
        };
        if op.as_object().map(|v| v.len()) != Some(3) || op["op"] != "trim" {
            return Err((
                "INVALID_INPUT",
                "/operations/0",
                "Expected op, region and maxLengthMm.",
            ));
        }
        if op["region"] != REGION {
            return Err((
                "UNSUPPORTED_REGION",
                "/operations/0/region",
                "Select beard.chin.",
            ));
        }
        let cap = op["maxLengthMm"]
            .as_f64()
            .filter(|v| (0.0..=50.0).contains(v))
            .ok_or((
                "CONTROL_OUT_OF_RANGE",
                "/operations/0/maxLengthMm",
                "Choose 0 to 50 mm.",
            ))?;
        // Replay from the original to avoid accumulating f32 rounding on repeated trims.
        let cap = cap.min(self.cap.unwrap_or(cap));
        let patch = self.clipped(Some(cap));
        let mut ids: Vec<_> = patch
            .strands
            .iter()
            .zip(&self.current.strands)
            .filter_map(|(a, b)| (a.points != b.points).then_some(a.id))
            .collect();
        ids.sort_unstable();
        let mut out = json!({"changed":if ids.is_empty(){vec![]}else{vec![REGION]},"warnings":[],"affectedIds":ids});
        self.preview = Some(Preview {
            token: format!("pv{}", self.used.len() + 1),
            patch,
            cap,
            ids,
        });
        let mut result = self.summary();
        for key in ["changed", "warnings", "affectedIds"] {
            result[key] = out[key].take();
        }
        Ok(result)
    }

    fn resolve(&mut self, input: &Value, apply: bool) -> Result<Value, Failure> {
        let Some(preview) = self
            .preview
            .as_ref()
            .filter(|p| input["preview"] == p.token)
        else {
            return Err(("STALE_PREVIEW", "/preview", "Create a fresh preview."));
        };
        if apply && preview.ids.is_empty() {
            return Err(("NO_CHANGE", "/preview", "Use a shorter cap or cancel."));
        }
        let preview = self.preview.take().expect("preview checked above");
        if apply {
            if self.undo.len() == UNDO_DEPTH {
                self.undo.pop_front();
            }
            self.undo.push_back(self.cap);
            self.current = preview.patch;
            self.cap = Some(preview.cap);
            self.revision += 1;
        }
        let mut result = self.summary();
        if apply {
            result["undo"] = json!(format!("u{}", self.revision));
        }
        Ok(result)
    }

    fn undo(&mut self) -> Result<Value, Failure> {
        if self.preview.is_some() {
            return Err(("PREVIEW_ACTIVE", "", "Cancel the preview first."));
        }
        let cap = self
            .undo
            .pop_back()
            .ok_or(("NO_HISTORY", "", "No saved trim to undo."))?;
        self.current = self.clipped(cap);
        self.cap = cap;
        self.revision += 1;
        Ok(self.summary())
    }
}
