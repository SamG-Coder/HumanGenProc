//! Desktop assembly inspector. Only protected pixels leave the render worker.
use eframe::egui;
use human_body_render::{ALL, HAIR, Renderer, layer_names};
use sha2::{Digest, Sha256};
use std::{
    f32::consts::{FRAC_PI_2, PI, TAU},
    fs::File,
    io::{BufReader, Read},
    path::Path,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
};

// Reproject all resident geometry on the GPU at 2160 px high. Zoom never
// magnifies the previous egui texture. Maintain the web viewport aspect.
const SIZE: [usize; 2] = [1980, 2160];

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
enum Focus {
    Full,
    Head,
    Torso,
    Legs,
}

impl Focus {
    /// (target height in metres, default zoom, maximum zoom)
    fn projection(self) -> (f32, f32, f32) {
        match self {
            Self::Full => (0.865, 1., 6.),
            Self::Head => (1.598, 7., 16.),
            Self::Torso => (1.185, 2.7, 6.),
            Self::Legs => (0.435, 2.1, 6.),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct View {
    focus: Focus,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    mask: u32,
    state: Option<&'static str>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            focus: Focus::Full,
            yaw: 0.,
            pitch: 0.,
            zoom: 1.,
            mask: ALL,
            state: None,
        }
    }
}

impl View {
    fn focus_on(&mut self, focus: Focus) {
        self.focus = focus;
        self.pitch = 0.;
        self.zoom = focus.projection().1;
    }

    fn reset_camera(&mut self) {
        self.focus_on(Focus::Full);
        self.yaw = 0.;
    }

    fn toggle(&mut self, bit: u32) {
        if self.mask != bit {
            self.mask ^= bit;
        }
    }

    fn orbit(&mut self, delta: egui::Vec2) {
        self.yaw = (self.yaw - 0.007 * delta.x + PI).rem_euclid(TAU) - PI;
        self.pitch = (self.pitch + 0.007 * delta.y).clamp(-1.5, 1.5);
    }
}

struct Inventory {
    selected: Option<&'static str>,
    sampled_skin: bool,
    sampled_tissue: bool,
    sampled_render_tissue: bool,
    upgraded: usize,
    polygons: Vec<(usize, usize)>,
    states: Vec<&'static str>,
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

fn label(state: Option<&str>) -> String {
    match state.and_then(|key| key.split_once('/')) {
        Some(("fat", n)) => format!("Rest · {n}% fat"),
        Some(("motion", n)) => format!("Walk · frame {n}"),
        Some(("eyes", "blink")) => "Blink".into(),
        Some(("eyes", "rest")) => "Eyes · rest".into(),
        Some(("eyes", gaze)) => format!("Gaze · {gaze}"),
        _ => state.unwrap_or("Rest · 12% fat").to_owned(),
    }
}

fn read_bounded(path: &Path, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut file = File::open(path)?.take(limit + 1);
    let mut data = Vec::new();
    file.read_to_end(&mut data)?;
    if data.len() as u64 > limit {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Asset too large",
        ));
    }
    Ok(data)
}

fn tissue_file(
    local: &Path,
    name: &str,
    size: u64,
    digest: &str,
) -> Result<Option<Vec<u8>>, String> {
    let path = local.join(name);
    if !path
        .try_exists()
        .map_err(|_| format!("Cannot inspect {name}."))?
    {
        return Ok(None);
    }
    let bytes = read_bounded(&path, size)
        .map_err(|_| format!("Cannot read bounded tissue capture {name}."))?;
    if bytes.len() as u64 != size || format!("{:x}", Sha256::digest(&bytes)) != digest {
        return Err(format!(
            "Unexpected tissue sample count or digest for {name}."
        ));
    }
    Ok(Some(bytes))
}

fn prepare(
    folder: &Path,
    state: Option<&str>,
) -> Result<(Inventory, human_assembly::Assembly), String> {
    let manifest = read_bounded(&folder.join("manifest.json"), 1 << 20)
        .map_err(|_| "Cannot read .local/assembly/manifest.json. Start from the project root with the local assembly installed.")?;
    let manifest = String::from_utf8(manifest).map_err(|_| "Invalid manifest text")?;
    let file = File::open(folder.join("data.bin"))
        .map_err(|_| "Cannot read .local/assembly/data.bin. Check the Blender extraction.")?;
    let mut body = human_assembly::load_reader(&manifest, BufReader::new(file))?;
    if let Some(key) = state {
        if !human_assembly::states::keys().contains(&key) {
            return Err("Unsupported assembly state".into());
        }
        let local = folder.parent().ok_or("Missing local data directory")?;
        let path = local.join(format!("{key}.bin"));
        // At most one xyz f32 triple per original vertex and active hair point.
        let limit = (body
            .meshes
            .iter()
            .map(|mesh| mesh.vertices.len())
            .sum::<usize>()
            + body
                .hair
                .iter()
                .map(|group| group.positions.len())
                .sum::<usize>()) as u64
            * 12;
        let bytes = read_bounded(&path, limit).map_err(|_| {
            format!("Missing or oversized local state {key}. Rebuild its Blender extraction.")
        })?;
        human_assembly::states::apply(&mut body, key, &bytes)?;
    }
    let skin = folder
        .parent()
        .ok_or("Missing local data directory")?
        .join("skin/attributes.bin");
    if skin
        .try_exists()
        .map_err(|_| "Cannot inspect local skin attributes.")?
    {
        let bytes = read_bounded(&skin, 6 << 20)
            .map_err(|_| "Cannot read skin attributes within 6 MiB.")?;
        human_skin::load(&bytes)?;
        body.skin_attributes = Some(bytes.into());
    }
    let local = folder.parent().ok_or("Missing local data directory")?;
    body.tissue_attributes = tissue_file(
        local,
        "tissue/attributes.bin",
        26_697_567,
        "d0c3dd8d427b64bf04f49d191613ddcc96af7899384ecea8e9a6b45d3b3bd934",
    )?;
    body.render_tissue_attributes = tissue_file(
        local,
        "tissue/render.bin",
        38_444_223,
        "c8e8cfd7aac7175a003be6af0901d17e122223b62e8ef135990abc67a1748d3d",
    )?;
    let names = layer_names(&body);
    if names.len() != 25 || body.hair.len() != 22 {
        return Err("Incomplete assembly. No partial preview will be displayed.".into());
    }
    let polygon_totals = |body: &human_assembly::Assembly| {
        names
            .iter()
            .map(|name| {
                body.meshes
                    .iter()
                    .filter(|mesh| &mesh.layer == name)
                    .map(|mesh| mesh.material_slots.len())
                    .sum::<usize>()
            })
            .collect::<Vec<_>>()
    };
    let original = polygon_totals(&body);
    let quality = local.join("quality_mesh");
    let json = quality.join("render.json");
    let data = quality.join("render.bin");
    let upgraded = match (json.try_exists(), data.try_exists()) {
        (Ok(false), Ok(false)) => 0,
        (Ok(true), Ok(true)) => {
            let bytes = read_bounded(&json, 4 << 20).map_err(|_| "Cannot read render manifest.")?;
            let manifest =
                std::str::from_utf8(&bytes).map_err(|_| "Invalid render manifest text.")?;
            let reader = BufReader::new(File::open(data).map_err(|_| "Cannot read render mesh.")?);
            let pose = state.and_then(|key| {
                human_assembly::quality::pose_bytes(key)
                    .map(|size| (key, size, local.join(format!("render_states/{key}.bin"))))
            });
            if let Some((key, size, path)) = pose
                && path
                    .try_exists()
                    .map_err(|_| "Cannot inspect posed render mesh.")?
            {
                let file = File::open(path).map_err(|_| "Cannot read posed render mesh.")?;
                if file
                    .metadata()
                    .map_err(|_| "Cannot inspect pose size.")?
                    .len()
                    != size
                {
                    return Err("Unexpected posed render mesh size.".into());
                }
                human_assembly::quality::apply_posed_reader(
                    &mut body,
                    manifest,
                    reader,
                    key,
                    BufReader::new(file),
                )?
            } else {
                human_assembly::quality::apply_reader(&mut body, manifest, reader, state)?
            }
        }
        _ => return Err("Incomplete render mesh. Check render.json and render.bin.".into()),
    };
    if upgraded != human_assembly::quality::SURFACES
        || body.skin_attributes.is_none()
        || body.tissue_attributes.is_none()
        || body.render_tissue_attributes.is_none()
    {
        return Err("Full render geometry, posed surfaces and sampled materials required.".into());
    }
    let inventory = Inventory {
        polygons: original.into_iter().zip(polygon_totals(&body)).collect(),
        upgraded,
        sampled_tissue: body.tissue_attributes.is_some(),
        sampled_render_tissue: body.render_tissue_attributes.is_some(),
        selected: state.and_then(|selected| {
            human_assembly::states::keys()
                .into_iter()
                .find(|&k| k == selected)
        }),
        sampled_skin: body.skin_attributes.is_some(),
        states: human_assembly::states::keys()
            .into_iter()
            .filter(|&key| {
                folder.parent().is_some_and(|dir| {
                    dir.join(format!("{key}.bin")).metadata().is_ok_and(|m| {
                        m.is_file() && Some(m.len()) == human_assembly::states::state_bytes(key)
                    })
                })
            })
            .collect(),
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
    Ok((inventory, body))
}

fn load(folder: &Path, state: Option<&str>) -> Result<(Inventory, Renderer), String> {
    let (inventory, body) = prepare(folder, state)?;
    let renderer = pollster::block_on(Renderer::native(SIZE[0] as u32, SIZE[1] as u32, &body))?;
    Ok((inventory, renderer))
}

fn frame(renderer: &mut Renderer, view: View) -> Result<egui::ColorImage, String> {
    renderer.draw_at(
        view.yaw,
        view.pitch,
        view.zoom,
        view.mask,
        view.focus.projection().0,
    )?;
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
    let folder = Path::new(".local/assembly");
    let mut current = None;
    let (inventory, mut renderer) = load(folder, current)?;
    if output.send(Update::Loaded(inventory)).is_err() {
        return Ok(());
    }
    ctx.request_repaint();
    for view in input {
        if current != view.state {
            // Release the old GPU buffers before decoding another full assembly.
            drop(renderer);
            let (inventory, next) = load(folder, view.state)?;
            renderer = next;
            current = view.state;
            if output.send(Update::Loaded(inventory)).is_err() {
                break;
            }
        }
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
                        ui.weak("Full assembly");
                        ui.button("Lock session").clicked()
                    })
                    .inner;
                if !lock {
                    if let Some(info) = &self.inventory {
                        ui.add_enabled_ui(!self.busy, |ui| {
                            egui::ComboBox::from_label("State")
                                .selected_text(label(self.view.state))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.view.state, None, label(None));
                                    for &key in &info.states {
                                        ui.selectable_value(
                                            &mut self.view.state,
                                            Some(key),
                                            label(Some(key)),
                                        );
                                    }
                                });
                        });
                        if info.selected == self.view.state {
                            controls(ui, info, &mut self.view);
                        } else {
                            ui.spinner();
                            ui.label("Verifying selected state and render detail…");
                        }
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
            if let Some(texture) = &self.texture
                && self.displayed.is_some_and(|v| v.state == self.view.state)
            {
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
    ui.label(if info.sampled_skin {
        "Skin · Blender vertex samples"
    } else {
        "Skin · diagnostic colours"
    });
    ui.label(if info.sampled_tissue {
        "Tissues · Blender samples"
    } else {
        "Tissues · diagnostic colours"
    });
    if info.upgraded > 0 {
        ui.label(if info.sampled_render_tissue {
            "Upgraded tissues · Blender samples"
        } else {
            "Upgraded tissues · material colours"
        });
    }
    ui.label(format!("Render mesh upgrades   {} / 457", info.upgraded));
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
            view.reset_camera();
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (name, focus) in [
            ("Full", Focus::Full),
            ("Head", Focus::Head),
            ("Torso", Focus::Torso),
            ("Legs", Focus::Legs),
        ] {
            if ui.selectable_label(view.focus == focus, name).clicked() {
                view.focus_on(focus);
            }
        }
    });
    ui.add(egui::Slider::new(&mut view.zoom, 0.5..=view.focus.projection().2).text("Zoom"));
    ui.weak("Drag the model to orbit");
    ui.separator();
    ui.label(format!("{} / 26 groups visible", view.mask.count_ones()));
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (index, (name, n)) in info.layers.iter().enumerate() {
            layer(ui, view, 1 << index, format!("{name}  ·  {n}"));
            let (before, after) = info.polygons[index];
            if before != after {
                ui.weak(format!("     {before} → {after} polygons"));
            }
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
            selected: None,
            sampled_skin: false,
            sampled_tissue: false,
            sampled_render_tissue: false,
            upgraded: 0,
            polygons: vec![],
            states: vec![],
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
        view.orbit(egui::vec2(20., 0.));
        assert!(view.yaw < 0.);
        view.orbit(egui::vec2(3000., -800.));
        assert!((-PI..=PI).contains(&view.yaw));
        assert_eq!(view.pitch, -1.5);
    }

    #[test]
    fn camera_presets_preserve_selected_assembly() {
        let mut view = View {
            mask: 3,
            state: Some("fat/25"),
            pitch: 0.5,
            yaw: 1.3,
            ..View::default()
        };
        for (focus, height, zoom, limit) in [
            (Focus::Torso, 1.185, 2.7, 6.),
            (Focus::Legs, 0.435, 2.1, 6.),
            (Focus::Head, 1.598, 7., 16.),
        ] {
            view.focus_on(focus);
            assert_eq!(
                (
                    view.focus.projection().0,
                    view.zoom,
                    view.focus.projection().2
                ),
                (height, zoom, limit)
            );
            assert_eq!((view.yaw, view.pitch), (1.3, 0.));
        }
        view.zoom = 16.;
        view.reset_camera();
        assert!(view.focus == Focus::Full);
        assert_eq!((view.yaw, view.pitch, view.zoom), (0., 0., 1.));
        assert_eq!((view.mask, view.state), (3, Some("fat/25")));
    }

    #[test]
    fn state_names_preserve_source_distinctions() {
        assert_eq!(label(None), "Rest · 12% fat");
        assert_eq!(label(Some("fat/18")), "Rest · 18% fat");
        assert_eq!(label(Some("motion/18")), "Walk · frame 18");
        assert_eq!(label(Some("eyes/up")), "Gaze · up");
        assert_eq!(label(Some("eyes/blink")), "Blink");
    }

    // Frontal privacy core can translate during gait. Require an opaque charcoal
    // block in the pelvic band, independently of the renderer tests at its projected centre.
    fn assert_covered(image: &egui::ColorImage) {
        let [width, height] = SIZE;
        let covered = (height * 45 / 100..height * 60 / 100).step_by(8).any(|y| {
            (width * 45 / 100..width * 55 / 100).step_by(8).any(|x| {
                (y..y + 32).all(|row| {
                    image.pixels()[row * width + x..row * width + x + 32]
                        .iter()
                        .all(|p| p.a() == 255 && p.r() < 110 && p.b() > p.r())
                })
            })
        });
        assert!(covered, "Missing charcoal privacy core");
    }

    #[test]
    #[ignore = "requires the local verified Blender state files and native GPU"]
    fn state_switch_rebuilds_the_base() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/assembly");
        let keys = human_assembly::states::keys();
        assert!(!keys.is_empty());
        let (_, mut renderer) = load(&dir, None).unwrap();
        let rest = frame(&mut renderer, View::default()).unwrap();
        drop(renderer);
        for key in keys {
            println!("Checking {key}");
            let (inventory, mut renderer) = load(&dir, Some(key)).unwrap();
            assert_eq!(inventory.mask(Preset::All), ALL);
            assert_eq!(inventory.selected, Some(key));
            println!(
                "   {} upgrades, {} vertices, {} triangles",
                inventory.upgraded, inventory.vertices, inventory.triangles
            );
            let image = frame(&mut renderer, View::default()).unwrap();
            assert_covered(&image);
            // Eye surface changes can be subpixel in the full-body framing.
            if key.starts_with("fat/") || key.starts_with("motion/") {
                assert!(
                    image.pixels() != rest.pixels(),
                    "No visible change at {key}"
                );
            }
        }
        let (_, mut renderer) = load(&dir, None).unwrap();
        assert!(frame(&mut renderer, View::default()).unwrap().pixels() == rest.pixels());
    }

    #[test]
    fn present_invalid_tissue_cannot_select_fallback() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(
            tissue_file(dir, "not-present.bin", 1, "")
                .unwrap()
                .is_none()
        );
        assert!(tissue_file(dir, "Cargo.toml", 1, "").is_err());
        let len = dir.join("Cargo.toml").metadata().unwrap().len();
        assert!(tissue_file(dir, "Cargo.toml", len, "").is_err());
    }

    #[test]
    #[ignore = "requires Blender skin, tissue and render mesh captures, CPU only"]
    fn upgraded_assembly() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/assembly");
        let (info, _) = prepare(&dir, None).unwrap();
        assert!(info.sampled_skin && info.sampled_tissue && info.sampled_render_tissue);
        assert_eq!(info.upgraded, 457);
        assert_eq!((info.vertices, info.triangles), (12_471_853, 24_886_457));
        let delta = info.polygons.iter().map(|(a, b)| b - a).sum::<usize>();
        assert_eq!(delta, 4_591_232);
    }

    #[test]
    fn reject_missing_reference() {
        assert!(load(Path::new("absent-assembly"), None).is_err());
    }

    #[test]
    #[ignore = "requires verified Blender assembly and native GPU"]
    fn all_groups_render() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/assembly");
        let (info, mut gpu) = load(&dir, None).unwrap();
        assert_eq!((info.meshes, info.strands), (2164, 204380));
        assert_eq!(info.upgraded, 457);
        assert_eq!((info.vertices, info.triangles), (12_471_853, 24_886_457));
        assert!(info.polygons.iter().any(|(before, after)| before != after));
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
            assert_covered(&image);
            if let Some(old) = previous {
                assert!(image.pixels() != old);
            }
            previous = Some(image.pixels().to_vec());
        }
    }
}
