//! Interactive M1 host. The only accepted scene is the isolated chin fixture.
use eframe::egui;
use human_model::{Patch, Session};
use human_render::Renderer;
use serde_json::{Value, json};

const SIZE: [usize; 2] = [1200, 900];

fn main() -> eframe::Result {
    let reference = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [arg] if arg == "--reference" => true,
        _ => {
            eprintln!("Usage: human-desktop [--reference]");
            std::process::exit(2)
        }
    };
    eframe::run_native(
        "HumanGenProc",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1220., 760.])
                .with_min_inner_size([780., 570.]),
            ..Default::default()
        },
        Box::new(move |_| {
            Ok(Box::new(App {
                reference,
                ..Default::default()
            }))
        }),
    )
}

#[derive(Default)]
struct App {
    reference: bool,
    confirmed: bool,
    studio: Option<Studio>,
    error: String,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        if let Some(studio) = self.studio.as_mut() {
            match studio.show(ui, self.reference) {
                Ok(false) => return,
                Ok(true) => self.error.clear(),
                Err(message) => self.error = message,
            }
            self.studio = None;
            self.confirmed = false;
            ui.ctx().request_repaint();
            return;
        }
        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(ui.available_height() * 0.29);
            ui.vertical_centered(|ui| {
                ui.heading("HumanGenProc");
                ui.label("Adult character studio   /   Local session");
                ui.add_space(20.);
                ui.checkbox(&mut self.confirmed, "I confirm I am older than 18");
                ui.add_space(10.);
                if ui
                    .add_enabled(self.confirmed, egui::Button::new("Open grooming studio"))
                    .clicked()
                {
                    match Studio::open(self.reference) {
                        Ok(studio) => self.studio = Some(studio),
                        Err(error) => {
                            self.error = error;
                            self.confirmed = false;
                        }
                    }
                    ui.ctx().request_repaint();
                }
                if ui.button("Leave").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ui.colored_label(egui::Color32::LIGHT_RED, &self.error);
            });
        });
    }
}

struct Editor {
    original: Patch,
    session: Session,
    state: Value,
    sequence: u64,
    cap: f32,
    error: String,
    compare: bool,
}

#[derive(Clone, Copy)]
enum Action {
    Preview,
    Apply,
    Cancel,
    Undo,
}

impl Editor {
    fn new(original: Patch) -> Result<Self, String> {
        let mut session = Session::new(original.clone())?;
        let state = session.dispatch("human_inspect", json!({"v":1,"project":"chin"}), false);
        if state["ok"] != true {
            return Err("Cannot inspect the selected asset.".into());
        }
        Ok(Self {
            original,
            session,
            state,
            sequence: 0,
            cap: 3.,
            error: String::new(),
            compare: false,
        })
    }

    fn submit(&mut self, action: Action) -> bool {
        self.sequence += 1;
        let mut input = json!({"v":1,"project":"chin","requestId":format!("desktop-{}",self.sequence),
            "revision":self.state["revision"]});
        let tool = match action {
            Action::Preview => {
                input["operations"] =
                    json!([{"op":"trim","region":"beard.chin","maxLengthMm":self.cap}]);
                "human_groom_edit"
            }
            Action::Apply | Action::Cancel => {
                input["preview"] = self.state["preview"].clone();
                if matches!(action, Action::Apply) {
                    "human_preview_apply"
                } else {
                    "human_preview_cancel"
                }
            }
            Action::Undo => "human_undo",
        };
        let response =
            self.session
                .dispatch(tool, input, matches!(action, Action::Apply | Action::Undo));
        if response["ok"] != true {
            self.error = response["error"]["message"]
                .as_str()
                .unwrap_or("Operation rejected")
                .into();
            return false;
        }
        self.error.clear();
        self.state = response;
        self.compare = false;
        true
    }

    fn visible(&self) -> &Patch {
        if self.compare {
            &self.original
        } else {
            self.session.visible()
        }
    }
}

struct Studio {
    editor: Editor,
    renderer: Renderer,
    camera: [f32; 3],
    texture: Option<egui::TextureHandle>,
    dirty: bool,
    geometry_changed: bool,
}

const HOME: [f32; 3] = [0., -0.3, 1.];

// Empty input is the host's synthetic sentinel, never a valid reference.
fn read_reference(reader: impl std::io::Read) -> Result<String, String> {
    use std::io::Read;
    let mut raw = String::new();
    reader
        .take(4_000_001)
        .read_to_string(&mut raw)
        .map_err(|_| "Cannot read chin reference.")?;
    if raw.is_empty() || raw.len() > 4_000_000 {
        return Err("Chin reference is empty or too large.".into());
    }
    Ok(raw)
}

impl Studio {
    fn open(reference: bool) -> Result<Self, String> {
        let raw = if reference {
            let file = std::fs::File::open(".local/chin.json")
                .map_err(|_| "Run from the project root with a local Blender chin extraction.")?;
            read_reference(file)?
        } else {
            String::new()
        };
        let editor = Editor::new(human_host::load_patch(&raw)?)?;
        let renderer = pollster::block_on(Renderer::native(
            SIZE[0] as u32,
            SIZE[1] as u32,
            editor.visible(),
        ))?;
        Ok(Self {
            editor,
            renderer,
            camera: HOME,
            texture: None,
            dirty: true,
            geometry_changed: false,
        })
    }

    fn controls(&mut self, ui: &mut egui::Ui, reference: bool) -> bool {
        ui.spacing_mut().item_spacing.y = 10.;
        ui.heading("HumanGenProc");
        ui.weak(if reference {
            "Blender   /   Groom · 240"
        } else {
            "Synthetic   /   Test fixture"
        });
        ui.separator();
        ui.heading("Jaw and chin");
        let ed = &mut self.editor;
        let pending = ed.state["preview"].is_string();
        ui.label(format!(
            "{} strands     Revision {}",
            ed.state["strandCount"], ed.state["revision"]
        ));
        ui.label(format!(
            "Mean length   {:.2} mm",
            ed.state["meanLengthMm"].as_f64().unwrap_or_default()
        ));
        ui.separator();
        ui.label("Trim to maximum length");
        ui.add_enabled(
            !pending,
            egui::Slider::new(&mut ed.cap, 0.0..=50.0)
                .step_by(0.1)
                .suffix(" mm"),
        );
        if pending {
            ui.label(format!("{} strands affected", ed.state["changedCount"]));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !ed.compare && ed.state["changedCount"] != 0,
                        egui::Button::new("Apply trim"),
                    )
                    .clicked()
                {
                    self.geometry_changed |= ed.submit(Action::Apply);
                }
                if ui.button("Cancel").clicked() {
                    self.geometry_changed |= ed.submit(Action::Cancel);
                }
            });
        } else {
            ui.horizontal(|ui| {
                if ui.button("Preview trim").clicked() {
                    self.geometry_changed |= ed.submit(Action::Preview);
                }
                if ui
                    .add_enabled(ed.state["canUndo"] == true, egui::Button::new("Undo"))
                    .clicked()
                {
                    self.geometry_changed |= ed.submit(Action::Undo);
                }
            });
        }
        self.geometry_changed |= ui.checkbox(&mut ed.compare, "Show original").changed();
        if !ed.error.is_empty() {
            ui.colored_label(egui::Color32::LIGHT_RED, &ed.error);
        }
        ui.separator();
        ui.label("Drag the image to orbit");
        self.dirty |= ui
            .add(egui::Slider::new(&mut self.camera[2], 0.6..=2.0).text("Zoom"))
            .changed();
        if ui.button("Reset camera").clicked() {
            self.camera = HOME;
            self.dirty = true;
        }
        ui.separator();
        ui.button("Lock session").clicked()
    }

    fn show(&mut self, ui: &mut egui::Ui, reference: bool) -> Result<bool, String> {
        if egui::Panel::right("inspector")
            .default_size(260.)
            .resizable(false)
            .show(ui, |ui| self.controls(ui, reference))
            .inner
        {
            return Ok(true);
        }
        egui::CentralPanel::default()
            .show(ui, |ui| -> Result<(), String> {
                let size = egui::vec2(SIZE[0] as f32, SIZE[1] as f32);
                let area = ui.available_rect_before_wrap();
                let rect = egui::Rect::from_center_size(
                    area.center(),
                    size * (area.width() / size.x).min(area.height() / size.y),
                );
                let response = ui.allocate_rect(rect, egui::Sense::drag());
                if response.dragged() {
                    let delta = response.drag_delta();
                    self.camera[0] = (self.camera[0] + delta.x * 0.006).clamp(-1.3, 1.3);
                    self.camera[1] = (self.camera[1] + delta.y * 0.006).clamp(-1.2, 1.2);
                    self.dirty = true;
                }
                // The initial desktop bridge reads back only when content changes.
                if self.dirty || self.geometry_changed {
                    let [yaw, pitch, zoom] = self.camera;
                    if self.geometry_changed {
                        self.renderer
                            .draw(self.editor.visible(), yaw, pitch, zoom)?;
                        self.geometry_changed = false;
                    } else {
                        self.renderer.redraw(yaw, pitch, zoom)?;
                    }
                    let image =
                        egui::ColorImage::from_rgba_unmultiplied(SIZE, &self.renderer.read_rgba()?);
                    if let Some(texture) = self.texture.as_mut() {
                        texture.set(image, egui::TextureOptions::LINEAR);
                    } else {
                        self.texture = Some(ui.ctx().load_texture(
                            "chin",
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                    self.dirty = false;
                }
                if let Some(texture) = &self.texture {
                    ui.painter().image(
                        texture.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
                        egui::Color32::WHITE,
                    );
                }
                Ok(())
            })
            .inner?;
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_reference_cannot_select_synthetic() {
        assert!(read_reference(std::io::empty()).is_err());
    }

    #[test]
    fn desktop_edit_sequence() {
        let mut ed = Editor::new(Patch::synthetic()).unwrap();
        assert!(ed.submit(Action::Preview), "{}", ed.error);
        assert_ne!(ed.visible(), &ed.original);
        ed.compare = true;
        assert_eq!(ed.visible(), &ed.original);
        assert!(ed.submit(Action::Cancel));
        assert_eq!(ed.visible(), &ed.original);
        assert!(ed.submit(Action::Preview));
        let trimmed = ed.visible().clone();
        assert!(ed.submit(Action::Apply));
        assert_eq!(ed.visible(), &trimmed);
        assert!(ed.submit(Action::Undo));
        assert_eq!(ed.visible(), &ed.original);
    }
}
