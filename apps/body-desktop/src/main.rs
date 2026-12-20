//! Desktop assembly inspector. Only protected pixels leave the render worker.
use eframe::egui;
use human_body_render::{ALL, HAIR, Renderer, layer_names};
use std::{
    f32::consts::{FRAC_PI_2, PI, TAU},
    fs::{self, File},
    io::BufReader,
    path::Path,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
};

const SIZE: [usize; 2] = [1100, 1200];

fn main() -> eframe::Result {
    eframe::run_native(
        "HumanGenProc",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1240., 890.])
                .with_min_inner_size([760., 590.]),
            ..Default::default()
        },
        Box::new(|_| Ok(Box::<App>::default())),
    )
}

#[derive(Clone, Copy, PartialEq)]
struct View {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    mask: u32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            yaw: 0.,
            pitch: 0.,
            zoom: 1.,
            mask: ALL,
        }
    }
}

impl View {
    fn toggle(&mut self, bit: u32) {
        if self.mask != bit {
            self.mask ^= bit;
        }
    }

    fn orbit(&mut self, delta: egui::Vec2) {
        self.yaw = (self.yaw + 0.007 * delta.x + PI).rem_euclid(TAU) - PI;
        self.pitch = (self.pitch + 0.007 * delta.y).clamp(-1.5, 1.5);
    }
}

struct Inventory {
    layers: Vec<(String, usize)>,
    vertices: usize,
    triangles: usize,
    meshes: usize,
    regions: usize,
    strands: usize,
}

#[derive(Clone, Copy)]
enum Preset {
    All,
    Skeleton,
    Muscles,
    Organs,
    Skin,
}

impl Inventory {
    fn mask(&self, preset: Preset) -> u32 {
        let mut mask = 0;
        for (i, (name, _)) in self.layers.iter().enumerate() {
            let tissue = name
                .get(..3)
                .and_then(|s| s.strip_prefix('T')?.parse::<u8>().ok());
            let show = match preset {
                Preset::All => true,
                Preset::Skeleton => tissue.is_none(),
                Preset::Muscles => matches!(tissue, None | Some(1 | 3 | 4)),
                Preset::Organs => matches!(tissue, Some(5..=8)),
                Preset::Skin => tissue == Some(9),
            };
            if show {
                mask |= 1 << i;
            }
        }
        if matches!(preset, Preset::All | Preset::Skin) {
            mask |= HAIR;
        }
        mask
    }
}

fn load(folder: &Path) -> Result<(Inventory, Renderer), String> {
    let manifest = fs::read_to_string(folder.join("manifest.json"))
        .map_err(|_| "Cannot read .local/assembly/manifest.json. Start from the project root with the local assembly installed.")?;
    let file = File::open(folder.join("data.bin"))
        .map_err(|_| "Cannot read .local/assembly/data.bin. Check the Blender extraction.")?;
    let body = human_assembly::load_reader(&manifest, BufReader::new(file))?;
    let names = layer_names(&body);
    if names.len() != 25 || body.hair.len() != 22 {
        return Err("Incomplete assembly. No partial preview will be displayed.".into());
    }
    let inventory = Inventory {
        layers: names
            .into_iter()
            .map(|name| {
                let n = body.meshes.iter().filter(|mesh| mesh.layer == name).count();
                (name.split_whitespace().collect::<Vec<_>>().join(" "), n)
            })
            .collect(),
        vertices: body.meshes.iter().map(|mesh| mesh.vertices.len()).sum(),
        triangles: body.meshes.iter().map(|mesh| mesh.triangles.len()).sum(),
        meshes: body.meshes.len(),
        strands: body.hair.iter().map(|group| group.anchors.len()).sum(),
        regions: body.hair.len(),
    };
    let renderer = pollster::block_on(Renderer::native(SIZE[0] as u32, SIZE[1] as u32, &body))?;
    Ok((inventory, renderer))
}

fn frame(renderer: &mut Renderer, view: View) -> Result<egui::ColorImage, String> {
    renderer.draw(view.yaw, view.pitch, view.zoom, view.mask)?;
    let bytes = renderer.read_rgba()?;
    if bytes.len() != SIZE[0] * SIZE[1] * 4 {
        return Err("Invalid frame dimensions.".into());
    }
    Ok(egui::ColorImage::from_rgba_unmultiplied(SIZE, &bytes))
}

enum Update {
    Loaded(Inventory),
    Frame(View, egui::ColorImage),
    Failure(String),
}

// A single in-flight render bounds memory and coalesces continuous drag input.
// Dropping the studio closes both channels. No pending frame can enter a new session.
fn worker(
    input: Receiver<View>,
    output: &Sender<Update>,
    ctx: &egui::Context,
) -> Result<(), String> {
    let (inventory, mut renderer) = load(Path::new(".local/assembly"))?;
    if output.send(Update::Loaded(inventory)).is_err() {
        return Ok(());
    }
    ctx.request_repaint();
    for view in input {
        let image = frame(&mut renderer, view)?;
        if output.send(Update::Frame(view, image)).is_err() {
            break;
        }
        ctx.request_repaint();
    }
    Ok(())
}

struct Studio {
    inventory: Option<Inventory>,
    view: View,
    displayed: Option<View>,
    texture: Option<egui::TextureHandle>,
    busy: bool,
    request: Sender<View>,
    output: Receiver<Update>,
}

impl Studio {
    fn open(ctx: egui::Context) -> Result<Self, String> {
        let (request, input) = mpsc::channel();
        let (send, output) = mpsc::channel();
        thread::Builder::new()
            .name("assembly".into())
            .spawn(move || {
                if let Err(message) = worker(input, &send, &ctx) {
                    let _ = send.send(Update::Failure(message));
                    ctx.request_repaint();
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            inventory: None,
            view: View::default(),
            displayed: None,
            texture: None,
            busy: false,
            request,
            output,
        })
    }

    fn poll(&mut self, ctx: &egui::Context) -> Result<(), String> {
        loop {
            match self.output.try_recv() {
                Ok(Update::Failure(message)) => return Err(message),
                Ok(Update::Loaded(inventory)) => self.inventory = Some(inventory),
                Ok(Update::Frame(view, image)) => {
                    if let Some(texture) = self.texture.as_mut() {
                        texture.set(image, egui::TextureOptions::LINEAR);
                    } else {
                        self.texture =
                            Some(ctx.load_texture("assembly", image, egui::TextureOptions::LINEAR));
                    }
                    self.displayed = Some(view);
                    self.busy = false;
                }
                Err(TryRecvError::Disconnected) => return Err("Assembly worker stopped.".into()),
                Err(TryRecvError::Empty) => return Ok(()),
            }
        }
    }

    fn show(&mut self, ui: &mut egui::Ui) -> Result<bool, String> {
        self.poll(ui.ctx())?;
        let close = egui::Panel::right("layers")
            .default_size(310.)
            .min_size(255.)
            .show(ui, |ui| {
                ui.heading("HumanGenProc");
                let lock = ui
                    .horizontal(|ui| {
                        ui.weak("Assembly   /   REST 240");
                        ui.button("Lock session").clicked()
                    })
                    .inner;
                if !lock {
                    if let Some(info) = &self.inventory {
                        controls(ui, info, &mut self.view);
                    } else {
                        ui.spinner();
                        ui.label("Verifying the Blender assembly and loading GPU buffers…");
                    }
                }
                lock
            })
            .inner;
        if close {
            return Ok(true);
        }
        egui::CentralPanel::default().show(ui, |ui| {
            let area = ui.available_rect_before_wrap();
            let size = egui::vec2(SIZE[0] as f32, SIZE[1] as f32);
            let rect = egui::Rect::from_center_size(
                area.center(),
                size * (area.width() / size.x).min(area.height() / size.y),
            );
            let drag = ui.allocate_rect(rect, egui::Sense::drag());
            if drag.dragged() {
                self.view.orbit(drag.drag_delta());
            }
            if let Some(texture) = &self.texture {
                ui.painter().image(
                    texture.id(),
                    rect,
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                    egui::Color32::WHITE,
                );
            }
            if self.displayed != Some(self.view) {
                ui.painter().text(
                    area.left_top(),
                    egui::Align2::LEFT_TOP,
                    "Updating view…",
                    egui::FontId::proportional(14.),
                    egui::Color32::LIGHT_BLUE,
                );
            }
        });
        if self.inventory.is_some() && !self.busy && self.displayed != Some(self.view) {
            self.request
                .send(self.view)
                .map_err(|_| "Renderer unavailable.")?;
            self.busy = true;
        }
        if self.busy || self.inventory.is_none() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
        }
        Ok(false)
    }
}

fn controls(ui: &mut egui::Ui, info: &Inventory, view: &mut View) {
    ui.separator();
    ui.label(format!(
        "{} meshes   ·   {} vertices",
        info.meshes, info.vertices
    ));
    ui.label(format!(
        "{} triangles   ·   {} strands",
        info.triangles, info.strands
    ));
    ui.colored_label(egui::Color32::LIGHT_BLUE, "Opaque protection active");
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        for (text, preset) in [
            ("All", Preset::All),
            ("Skeleton", Preset::Skeleton),
            ("Muscles", Preset::Muscles),
            ("Organs", Preset::Organs),
            ("Skin", Preset::Skin),
        ] {
            let mask = info.mask(preset);
            if ui.selectable_label(view.mask == mask, text).clicked() && mask != 0 {
                view.mask = mask;
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (label, yaw) in [("Front", 0.), ("Side", FRAC_PI_2), ("Back", PI)] {
            if ui.button(label).clicked() {
                view.yaw = yaw;
                view.pitch = 0.;
            }
        }
        if ui.button("Reset").clicked() {
            *view = View::default();
        }
    });
    ui.add(egui::Slider::new(&mut view.zoom, 0.5..=6.).text("Zoom"));
    ui.weak("Drag the model to orbit");
    ui.separator();
    ui.label(format!("{} / 26 groups visible", view.mask.count_ones()));
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (index, (name, n)) in info.layers.iter().enumerate() {
            layer(ui, view, 1 << index, format!("{name}  ·  {n}"));
        }
        layer(ui, view, HAIR, format!("Hair  ·  {} regions", info.regions));
    });
}

fn layer(ui: &mut egui::Ui, view: &mut View, bit: u32, label: String) {
    let mut visible = view.mask & bit != 0;
    if ui
        .add_enabled(view.mask != bit, egui::Checkbox::new(&mut visible, label))
        .changed()
    {
        view.toggle(bit);
    }
}

#[derive(Default)]
struct App {
    confirmed: bool,
    studio: Option<Studio>,
    error: String,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        if let Some(studio) = self.studio.as_mut() {
            match studio.show(ui) {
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
            ui.add_space(ui.available_height() * 0.28);
            ui.vertical_centered(|ui| {
                ui.heading("HumanGenProc");
                ui.label("Full anatomy   /   Local assembly");
                ui.add_space(20.);
                ui.checkbox(&mut self.confirmed, "I confirm I am older than 18");
                ui.add_space(10.);
                if ui
                    .add_enabled(self.confirmed, egui::Button::new("Open assembly"))
                    .clicked()
                {
                    match Studio::open(ui.ctx().clone()) {
                        Ok(studio) => self.studio = Some(studio),
                        Err(error) => self.error = error,
                    }
                    ui.ctx().request_repaint();
                }
                if !self.error.is_empty() {
                    ui.colored_label(egui::Color32::LIGHT_RED, &self.error);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_match_layer_ids() {
        let info = Inventory {
            layers: [
                "T09 Skin",
                "Thorax",
                "T01 Cartilage",
                "T03 Joint",
                "T04 Muscle",
                "T05 Heart",
                "T06 Lymph",
                "T07 Sensory",
                "T08 Viscera",
                "T10 Fascia",
            ]
            .iter()
            .map(|name| (name.to_string(), 1))
            .collect(),
            vertices: 0,
            triangles: 0,
            meshes: 0,
            regions: 0,
            strands: 0,
        };
        assert_eq!(info.mask(Preset::Skeleton), 2);
        assert_eq!(info.mask(Preset::Muscles), 30);
        assert_eq!(info.mask(Preset::Organs), 480);
        assert_eq!(info.mask(Preset::Skin), HAIR | 1);
        let mut view = View::default();
        for i in 0..26 {
            view.toggle(1 << i);
        }
        assert_eq!(view.mask, HAIR);
        view.orbit(egui::vec2(3000., -800.));
        assert!((-PI..=PI).contains(&view.yaw));
        assert_eq!(view.pitch, -1.5);
    }

    #[test]
    fn reject_missing_reference() {
        assert!(load(Path::new("absent-assembly")).is_err());
    }

    #[test]
    #[ignore = "requires verified Blender assembly and native GPU"]
    fn all_groups_render() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/assembly");
        let (info, mut gpu) = load(&dir).unwrap();
        assert_eq!(
            (info.meshes, info.vertices, info.triangles, info.strands),
            (2164, 6730790, 13408377, 204380)
        );
        assert_eq!(info.mask(Preset::All), ALL);
        let mut previous = None;
        for mode in [
            Preset::All,
            Preset::Skeleton,
            Preset::Muscles,
            Preset::Organs,
            Preset::Skin,
        ] {
            let image = frame(
                &mut gpu,
                View {
                    mask: info.mask(mode),
                    ..View::default()
                },
            )
            .unwrap();
            assert!(
                image
                    .pixels()
                    .iter()
                    .any(|pixel| pixel.b() > 220 && pixel.r() < 30)
            );
            if let Some(old) = previous {
                assert!(image.pixels() != old);
            }
            previous = Some(image.pixels().to_vec());
        }
    }
}
