//! Local regression runner. Kept outside the normal build to avoid shipping geometry dumps.
use human_model::Session;
use human_render::Renderer;
use serde_json::{Value, json};
use std::{error::Error, fs, path::Path};

const WIDTH: u32 = 1200;
const HEIGHT: u32 = 900;

fn main() -> Result<(), Box<dyn Error>> {
    let local = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
    let raw = fs::read_to_string(local.join("chin.json"))?;
    if raw.is_empty() {
        return Err("Empty chin reference".into());
    }
    let patch = human_host::load_patch(&raw)?;
    let mut gpu = pollster::block_on(Renderer::native(WIDTH, HEIGHT, &patch))?;
    let mut session = Session::new(patch)?;
    let mut report = json!({});
    let mut uploads = vec![];
    let mut token = Value::Null;
    for stage in ["before", "preview", "applied", "undone"] {
        let mut request = json!({"v":1,"project":"chin","revision":0,"requestId":stage});
        let tool = match stage {
            "preview" => {
                request["operations"] =
                    json!([{"op":"trim","region":"beard.chin","maxLengthMm":3}]);
                "human_groom_edit"
            }
            "applied" => {
                request["preview"] = token.take();
                "human_preview_apply"
            }
            "undone" => {
                request["revision"] = json!(1);
                "human_undo"
            }
            _ => "human_inspect",
        };
        if stage == "before" {
            request = json!({"v":1,"project":"chin"});
        }
        let response = session.dispatch(tool, request, stage == "applied" || stage == "undone");
        if response["ok"] != true {
            return Err(response.to_string().into());
        }
        token = response["preview"].clone();
        gpu.draw(session.visible(), 0.25, -0.3, 1.0)?;
        uploads.push(gpu.upload_bytes());
        report[stage] = serde_json::to_value(session.visible())?;
        let file = fs::File::create(local.join(format!("{stage}.png")))?;
        let mut encoder = png::Encoder::new(file, WIDTH, HEIGHT);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()?
            .write_image_data(&gpu.read_rgba()?)?;
        println!(
            "{stage}: {} strands changed, {:?} bytes",
            response["changedCount"],
            gpu.upload_bytes()
        );
    }
    report["uploads"] = json!(uploads);
    fs::write(local.join("native.json"), serde_json::to_vec(&report)?)?;
    Ok(())
}
