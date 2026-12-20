//! Browser bridge for the complete protected assembly. Only counts leave the renderer.
use human_assembly::{Hair, load_reader, quality, states};
use human_body_render::{Lod, Renderer, layer_names};
use human_life::{beard, diet, fat, hair, height, muscle};
use js_sys::Uint8Array;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::{self, Read};
use wasm_bindgen::prelude::*;

// Stream into the importer's bounded scratch space. Passing &[u8] through
// wasm-bindgen would first duplicate the entire 351 MiB pack in WASM memory.
struct Input {
    bytes: Uint8Array,
    offset: u32,
}

impl Read for Input {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let count = (self.bytes.length() - self.offset).min(out.len() as u32);
        let end = self.offset + count;
        self.bytes
            .subarray(self.offset, end)
            .copy_to(&mut out[..count as usize]);
        self.offset = end;
        Ok(count as usize)
    }
}

fn tissue(bytes: Uint8Array, size: u32, digest: &str) -> Result<Option<Vec<u8>>, String> {
    if bytes.length() == 0 {
        return Ok(None);
    }
    if bytes.length() != size {
        return Err("Incorrect tissue data size".into());
    }
    let data = bytes.to_vec();
    if format!("{:x}", Sha256::digest(&data)) != digest {
        return Err("Unexpected tissue attribute digest".into());
    }
    Ok(Some(data))
}

#[wasm_bindgen]
pub struct Body {
    renderer: Renderer,
    presets: Option<states::Presets>,
    beard_pack: Vec<u8>,
    inventory: String,
    guides: Vec<Hair>,
    applied: Vec<Option<f64>>,
}

#[wasm_bindgen]
impl Body {
    pub fn recipe(seed: u32) -> Result<String, String> {
        let v = human_life::recipe::generate(seed)?;
        Ok(
            json!({"fat":v.fat_percent,"beard":v.beard,"step":v.beard_step,"cuts":v.cuts,
              "protein":v.protein_g,"carbs":v.carbs_g,"dietFat":v.fat_g,
              "days":v.diet_days,"heightCm":v.height_mm/10.,"frame":v.walk_frame,
              "gaze":v.gaze,"beardDays":v.beard_days})
            .to_string(),
        )
    }

    pub fn keys() -> String {
        json!(states::keys()).to_string()
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn open(
        canvas: web_sys::HtmlCanvasElement,
        manifest: String,
        bytes: Uint8Array,
        key: String,
        changes: Uint8Array,
        render_manifest: String,
        render: Uint8Array,
        pose: Uint8Array,
        skin: Uint8Array,
        tissues: Uint8Array,
        high_tissues: Uint8Array,
        beard_pack: Uint8Array,
        viewport: bool,
        previous: Option<Body>,
    ) -> Result<Body, String> {
        if bytes.length() != 368_354_628
            || changes.length() > 128 * 1024 * 1024
            || (key.is_empty() != (changes.length() == 0))
        {
            return Err("Unexpected assembly or state size".into());
        }
        // Move the renderer only. Release old scratch data before decoding
        // a complete pose in the bounded WASM address space.
        let resident = previous.map(|old| old.renderer);
        let mut body = load_reader(&manifest, Input { bytes, offset: 0 })?;
        let mut presets = (key.is_empty() || key.starts_with("fat/"))
            .then(|| states::Presets::capture(&body))
            .transpose()?;
        if !key.is_empty() {
            states::apply(&mut body, &key, &changes.to_vec())?;
        }
        let state = (!key.is_empty()).then_some(key.as_str());
        let upgraded = if !render_manifest.is_empty() {
            let input = Input {
                bytes: render,
                offset: 0,
            };
            if pose.length() != 0 {
                quality::apply_posed_reader(
                    &mut body,
                    &render_manifest,
                    input,
                    &key,
                    Input {
                        bytes: pose,
                        offset: 0,
                    },
                )?
            } else {
                quality::apply_reader(&mut body, &render_manifest, input, state)?
            }
        } else {
            0
        };
        if upgraded != if viewport { 0 } else { quality::SURFACES }
            || skin.length() == 0
            || tissues.length() == 0
            || (!viewport && high_tissues.length() == 0)
        {
            return Err("Selected geometry and sampled materials are required".into());
        }
        body.skin_attributes = tissue(
            skin,
            5_927_196,
            "fdfc88cf6f722bccc81784ecf907da4944b19103e8320f3b5813656ffea3d7ef",
        )?;
        body.tissue_attributes = tissue(
            tissues,
            26_697_567,
            "d0c3dd8d427b64bf04f49d191613ddcc96af7899384ecea8e9a6b45d3b3bd934",
        )?;
        if upgraded == quality::SURFACES {
            body.render_tissue_attributes = tissue(
                high_tissues,
                38_444_223,
                "c8e8cfd7aac7175a003be6af0901d17e122223b62e8ef135990abc67a1748d3d",
            )?;
        }
        let layers: Vec<_> = layer_names(&body)
            .iter()
            .map(|name| {
                let group = body.meshes.iter().filter(|mesh| &mesh.layer == name);
                json!({"name":name, "meshes":group.clone().count(),
                "vertices":group.clone().map(|m|m.vertices.len()).sum::<usize>(),
                "triangles":group.map(|m|m.triangles.len()).sum::<usize>()})
            })
            .collect();
        let lod = if viewport { Lod::Viewport } else { Lod::Full };
        let renderer = match resident {
            Some(renderer) => renderer.with_pose(&body, lod)?,
            None => Renderer::web_with_lod(canvas, &body, lod).await?,
        };
        let inventory = json!({
            "layers":layers, "regions":body.hair.len(),
            "strands":body.hair.iter().map(|h|h.anchors.len()).sum::<usize>(),
            "points":body.hair.iter().map(|h|h.positions.len()).sum::<usize>(),
            "geometryBytes":renderer.geometry_bytes(),"upgraded":upgraded,
            "sampledSkin":body.skin_attributes.is_some(),
            "sampledTissues":body.tissue_attributes.is_some() && (viewport || body.render_tissue_attributes.is_some())
        })
        .to_string();
        if let Some(rest) = &mut presets {
            rest.take_samples(&mut body);
        }
        if beard_pack.length() != 0 && beard_pack.length() as usize != human_assembly::beard::SIZE {
            return Err("Incorrect beard pack size".into());
        }
        let beard_pack = beard_pack.to_vec();
        if !beard_pack.is_empty() {
            human_assembly::beard::activate(&mut body, &beard_pack)?;
        }
        Ok(Self {
            presets,
            beard_pack,
            applied: vec![None; body.hair.len()],
            guides: body.hair,
            renderer,
            inventory,
        })
    }

    pub fn preset(&mut self, key: &str, changes: Uint8Array) -> Result<(), String> {
        let presets = self
            .presets
            .as_mut()
            .ok_or("Preset requires a rest assembly")?;
        if changes.length() as u64
            != if key.is_empty() {
                0
            } else {
                states::state_bytes(key).ok_or("Unknown preset")?
            }
        {
            return Err("Unexpected preset size".into());
        }
        let (patch, guides) = presets.stage(key, &changes.to_vec(), &self.beard_pack)?;
        self.renderer.replace_preset(patch)?;
        self.guides = guides;
        self.applied.fill(None);
        Ok(())
    }

    pub fn measurements(&self) -> String {
        let regions: Vec<_> = hair::REGIONS
            .iter()
            .map(|r| json!({"name":r.name,"max":r.max_mm,"mean":r.mean_mm,"count":r.active}))
            .collect();
        let beard_max = self
            .guides
            .iter()
            .filter(|g| is_beard(&g.name))
            .flat_map(|g| g.positions.chunks_exact(g.points))
            .map(length_mm)
            .fold(0., f64::max);
        json!({"regions":regions,"beardMax":beard_max,"height":height::REFERENCE_MM/10.,"england":height::ENGLAND_2024_MM/10.})
            .to_string()
    }

    pub fn diet(&self, protein: f64, carbs: f64, fat: f64, days: u32) -> Result<String, String> {
        diet_report(protein, carbs, fat, days)
    }
    pub fn height(&self, cm: f64) -> Result<String, String> {
        height_report(cm)
    }
    pub fn fat(&self, percent: f64) -> Result<String, String> {
        let v = fat::sample(percent)?;
        Ok(json!([
            v.key,
            v.skin_mm,
            v.envelope_mm,
            v.trunk_gain_l,
            v.arm_gain_l,
            v.leg_gain_l,
            v.head_neck_gain_l
        ])
        .to_string())
    }
    pub fn muscle(&self, frame: u32) -> Result<String, String> {
        let v = muscle::sample(frame)?;
        Ok(json!([v.rms_motion_mm, v.rms_deformation_mm, v.meshes]).to_string())
    }

    /// Work on an immutable source copy for reversible regional trims.
    pub fn groom(
        &mut self,
        limits: &[f64],
        enabled: bool,
        trim: f64,
        days: u32,
    ) -> Result<String, String> {
        if limits.len() != hair::REGIONS.len() || limits.iter().any(|x| !x.is_finite() || *x < 0.) {
            return Err("Invalid regional lengths".into());
        }
        let ceiling = beard::limit_mm(trim, days)?;
        let mut groom = self.guides.clone();
        let mut applied = self.applied.clone();
        let mut dirty = Vec::new();
        let mut beard_count = 0;
        let mut beard_length = 0.;
        let mut drawn = 0;
        let mut points = 0;
        for (index, g) in groom.iter_mut().enumerate() {
            let limit = if is_beard(&g.name) {
                if !enabled {
                    if applied[index].take().is_some() {
                        dirty.push(self.guides[index].name.as_str());
                    }
                    g.positions.clear();
                    g.radii.clear();
                    continue;
                }
                let lengths: Vec<_> = g.positions.chunks_exact(g.points).map(length_mm).collect();
                let stats = beard::simulate(&g.name, &lengths, trim, days)?;
                beard_count += stats.guides;
                beard_length += stats.mean_mm * stats.guides as f64;
                ceiling
            } else {
                let i = hair::REGIONS
                    .iter()
                    .position(|r| r.name == g.name)
                    .ok_or("Unknown guide region")?;
                limits[i]
            };
            if applied[index] != Some(limit) {
                dirty.push(self.guides[index].name.as_str());
                applied[index] = Some(limit);
            }
            hair::trim_guides(g.points, &mut g.positions, &mut g.radii, limit)?;
            for curve in g.positions.chunks_exact(g.points) {
                if let Some(last) = curve.windows(2).rposition(|pair| pair[0] != pair[1]) {
                    drawn += 1;
                    points += last + 2;
                }
            }
        }
        if !dirty.is_empty() {
            self.renderer.replace_groom_regions(&groom, &dirty)?;
            self.applied = applied;
        }
        Ok(json!([
            drawn,
            points,
            beard_count,
            beard_length / beard_count.max(1) as f64
        ])
        .to_string())
    }

    pub fn inventory(&self) -> String {
        self.inventory.clone()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        yaw: f32,
        pitch: f32,
        zoom: f32,
        mask: u32,
        focus_y: Option<f32>,
        pan_x: Option<f32>,
        pan_y: Option<f32>,
        height_cm: Option<f64>,
    ) -> Result<(), String> {
        draw_stature(
            &mut self.renderer,
            yaw,
            pitch,
            zoom,
            mask,
            focus_y,
            pan_x,
            pan_y,
            height_cm,
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_stature(
    renderer: &mut Renderer,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    mask: u32,
    focus_y: Option<f32>,
    pan_x: Option<f32>,
    pan_y: Option<f32>,
    height_cm: Option<f64>,
) -> Result<(), String> {
    let cm = height_cm.unwrap_or(height::REFERENCE_MM / 10.);
    let scale = studio_height(cm)?.scale as f32;
    let sole = (height::SOLE_MM / 1000.) as f32;
    // Regional cameras follow their original anatomical anchor. In the full
    // view the feet stay grounded, with a little extra room for tall builds.
    let (focus, fit) = match focus_y {
        Some(anchor) => (anchor * scale, 1.),
        None => {
            // The fixed camera has 188.7 cm of headroom above the sole.
            // Compress the last 16 cm to 3.2 cm of screen height, so the
            // silhouette still grows monotonically instead of clipping.
            let cm = cm as f32;
            let fit = (cm - 0.8 * (cm - 184.).max(0.)) / cm;
            // Offset the scaled model around the measured sole instead of zero.
            ((0.865 - sole) / fit + sole * scale, fit)
        }
    };
    renderer.draw_scaled(
        yaw,
        pitch,
        zoom * fit,
        mask,
        focus,
        [pan_x.unwrap_or_default(), pan_y.unwrap_or_default()],
        scale,
    )
}

pub(super) fn diet_report(protein: f64, carbs: f64, fat: f64, days: u32) -> Result<String, String> {
    let v = diet::simulate(protein, carbs, fat, days)?;
    Ok(json!([v.kcal_per_day, v.total_kcal]).to_string())
}
pub(super) fn height_report(cm: f64) -> Result<String, String> {
    let v = studio_height(cm)?;
    Ok(json!([
        v.scale,
        v.left_thigh_mm,
        v.right_thigh_mm,
        v.left_shank_mm,
        v.right_shank_mm
    ])
    .to_string())
}

// This is a framing limit for this editor, not a population range.
fn studio_height(cm: f64) -> Result<height::Preview, &'static str> {
    if !(140.0..=200.0).contains(&cm) {
        return Err("Choose a height between 140 and 200 cm");
    }
    height::preview(cm * 10.)
}

fn is_beard(name: &str) -> bool {
    matches!(name, "Upper lip" | "Jaw and chin" | "Cheeks")
}
fn length_mm(points: &[[f32; 3]]) -> f64 {
    points
        .windows(2)
        .map(|pair| {
            (0..3)
                .map(|i| (f64::from(pair[0][i]) - f64::from(pair[1][i])).powi(2))
                .sum::<f64>()
                .sqrt()
        })
        .sum::<f64>()
        * 1000.
}
