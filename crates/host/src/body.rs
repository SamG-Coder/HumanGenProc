//! Mutable surfaces and groom. Fixed anatomy exists only in device buffers.
use crate::design::{
    Groom,
    groom::{BANKS, Style, roots::Layout},
};
use human_assembly::{
    Assembly, Hair,
    states::{Composition, Presets},
};
use human_body_render::Renderer;
use human_life::{beard, hair, height};

pub(super) struct Body {
    pub(crate) renderer: Renderer,
    presets: Presets,
    #[cfg(target_arch = "wasm32")]
    beard: BeardSource,
    guides: Vec<Hair>,
    applied: Vec<Region>,
    layout: Layout,
}

pub(super) enum BeardSource {
    #[cfg(target_arch = "wasm32")]
    Captured(Vec<u8>),
    #[cfg(feature = "generated")]
    Generated(human_procedural::groom::Beard),
}

impl BeardSource {
    fn skin(body: &Assembly) -> Result<&human_assembly::Mesh, String> {
        body.meshes
            .get(1652)
            .filter(|mesh| mesh.layer.starts_with("T09 "))
            .ok_or_else(|| "Missing T09 skin for the generated groom".into())
    }

    #[cfg(feature = "generated")]
    pub(super) fn generate(body: &mut Assembly) -> Result<Self, String> {
        if !body.hair.is_empty() {
            return Err("Expected a guide-free rest body".into());
        }
        let skin = Self::skin(body)?;
        let hair = human_procedural::groom::rest(skin)?;
        let beard = human_procedural::groom::Beard::new(skin)?;
        body.hair = hair;
        Ok(Self::Generated(beard))
    }

    // Both cold entry and later edits pose the beard from the same rest banks.
    // The renderer receives dormant banks until the design enables the beard.
    pub(super) fn stage<'a>(
        &self,
        presets: &'a mut Presets,
        key: &str,
        changes: Composition,
    ) -> Result<(&'a Assembly, Vec<Hair>), String> {
        match self {
            #[cfg(target_arch = "wasm32")]
            Self::Captured(pack) => presets.stage_composition(key, changes, pack),
            #[cfg(feature = "generated")]
            Self::Generated(prepared) => {
                if !key.is_empty()
                    && !matches!(changes, Composition::Surface(_) | Composition::Exterior(_))
                {
                    return Err(
                        "Expected a surface-only composition for the generated groom".into(),
                    );
                }
                let (patch, mut guides) = presets.stage_composition(key, changes, &[])?;
                prepared.activate(Self::skin(patch)?, &mut guides)?;
                Ok((patch, guides))
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Region {
    limit: Option<f64>,
    style: Style,
    arc_mm: f64,
    strands: u64,
    points: u64,
}

#[derive(Default)]
#[cfg_attr(
    not(target_arch = "wasm32"),
    expect(dead_code, reason = "Only the Studio reports groom statistics")
)]
pub(super) struct GroomReport {
    pub strands: u64,
    pub points: u64,
    pub beard_guides: u64,
    pub beard_mean: f64,
}

impl Body {
    pub(super) fn layout(body: &Assembly) -> Result<Layout, String> {
        let skin = BeardSource::skin(body)?;
        Ok(crate::design::groom::roots::sample(
            &skin.vertices,
            &skin.triangles,
        ))
    }

    pub(super) fn new(
        renderer: Renderer,
        presets: Presets,
        #[cfg(target_arch = "wasm32")] beard: BeardSource,
        guides: Vec<Hair>,
        layout: Layout,
    ) -> Self {
        Self {
            renderer,
            presets,
            #[cfg(target_arch = "wasm32")]
            beard,
            applied: vec![Region::default(); guides.len()],
            guides,
            layout,
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn geometry_bytes(&self) -> u64 {
        self.renderer.geometry_bytes()
    }

    pub(super) fn set_adipose(&mut self, enabled: bool) -> Result<(), String> {
        self.renderer.set_adipose(&mut self.presets, enabled)
    }

    #[cfg(all(feature = "exterior", target_arch = "wasm32"))]
    pub(super) fn adipose_ready(&self) -> bool {
        self.presets.adipose_ready()
    }

    #[cfg(all(feature = "exterior", target_arch = "wasm32"))]
    pub(super) fn adipose_rest_ready(&self) -> bool {
        self.presets.adipose_rest_ready()
    }

    #[cfg(all(feature = "exterior", target_arch = "wasm32"))]
    pub(super) fn restore_adipose(
        &mut self,
        key: &str,
        rest: Option<Vec<u8>>,
        delta: Vec<u8>,
    ) -> Result<(), String> {
        self.presets.restore_adipose(key, rest, delta)
    }

    /// The beard ceiling depends on the staged skin. Let the inspector
    /// prepare a candidate against it, without changing the current body.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn preset<T>(
        &mut self,
        key: &str,
        changes: Composition,
        prepare: impl FnOnce(f64) -> Result<(T, Groom), String>,
    ) -> Result<(T, GroomReport), String> {
        let (patch, mut guides) = match self.beard.stage(&mut self.presets, key, changes) {
            Ok(staged) => staged,
            Err(error) => {
                // Activation can fail after staging has installed the posed surfaces.
                self.presets.release();
                return Err(error);
            }
        };
        let mut applied = vec![Region::default(); guides.len()];
        let mut layout = Layout::default();
        let result = prepare(maximum_beard(&guides)).and_then(|(candidate, groom)| {
            layout = Self::layout(patch)?;
            let report = if groom.enabled || groom.trimmed() != 0 {
                Self::upload_groom(
                    &mut self.renderer,
                    &mut guides,
                    &mut applied,
                    &groom,
                    Some(patch),
                    &layout,
                )?
            } else {
                self.renderer.replace_preset(patch)?;
                GroomReport {
                    strands: patch.hair.iter().map(|b| b.anchors.len() as u64).sum(),
                    points: patch.hair.iter().map(|b| b.positions.len() as u64).sum(),
                    ..GroomReport::default()
                }
            };
            Ok::<_, String>((candidate, report))
        });
        // Preserve the previous on-demand surfaces if the fit or upload failed.
        let committed = match result {
            Ok(value) => {
                self.presets.commit_surfaces();
                value
            }
            Err(error) => {
                self.presets.release();
                return Err(error);
            }
        };
        self.layout = layout;
        self.guides = guides;
        self.applied = applied;
        Ok(committed)
    }

    pub(super) fn beard_max(&self) -> f64 {
        maximum_beard(&self.guides)
    }

    pub(super) fn groom(&mut self, groom: &Groom) -> Result<GroomReport, String> {
        Self::upload_groom(
            &mut self.renderer,
            &mut self.guides,
            &mut self.applied,
            groom,
            None,
            &self.layout,
        )
    }

    /// Build replacements only for banks whose cap changed. Restore original
    /// positions immediately after upload so extending a trim is lossless.
    fn upload_groom(
        renderer: &mut Renderer,
        guides: &mut [Hair],
        applied: &mut Vec<Region>,
        groom: &Groom,
        preset: Option<&Assembly>,
        layout: &Layout,
    ) -> Result<GroomReport, String> {
        // Styled banks temporarily replace the captured stubble. Always
        // restore the unedited source, including on a failed GPU upload.
        let mut saved = Vec::new();
        if groom.enabled && groom.beard_style != 0 {
            for (i, source) in guides.iter_mut().enumerate() {
                let Some(bank) = BANKS.iter().position(|&s| s == source.name) else {
                    continue;
                };
                let roots = &layout[bank];
                let points = if groom.grain == 3 { 21 } else { 13 };
                let mut positions = Vec::with_capacity(roots.len() * points);
                let mut radii = Vec::with_capacity(roots.len() * points);
                for (j, r) in roots.iter().enumerate() {
                    let radius = source.radii[j % source.anchors.len() * source.points];
                    positions.extend(std::iter::repeat_n(r.point, points));
                    let base = j * points;
                    positions[base + 1] = std::array::from_fn(|k| r.point[k] + 0.001 * r.normal[k]);
                    radii.extend(
                        (0..points).map(|k| {
                            radius * (1. - 0.92 * (k as f32 / (points - 1) as f32).powi(3))
                        }),
                    );
                }
                let styled = Hair {
                    name: source.name.clone(),
                    points,
                    positions,
                    radii,
                    anchors: roots.iter().map(|r| r.ids).collect(),
                    weights: roots.iter().map(|r| r.weights).collect(),
                };
                saved.push((i, std::mem::replace(source, styled)));
            }
        }
        let result = Self::upload_banks(renderer, guides, applied, groom, preset);
        for (i, source) in saved {
            guides[i] = source;
        }
        result
    }

    fn upload_banks(
        renderer: &mut Renderer,
        guides: &mut [Hair],
        applied: &mut Vec<Region>,
        groom: &Groom,
        preset: Option<&Assembly>,
    ) -> Result<GroomReport, String> {
        let Groom {
            limits,
            enabled,
            trim,
            days,
            ..
        } = *groom;
        if limits.iter().any(|n| !n.is_finite() || *n < 0.) {
            return Err("Invalid regional lengths".into());
        }
        let ceiling = beard::limit_mm(trim, days)?;
        let mut next = applied.clone();
        let mut staged = Vec::new();
        for (i, source) in guides.iter_mut().enumerate() {
            let beard_index = BANKS.iter().position(|&name| name == source.name);
            let (cap, style) = if let Some(index) = beard_index {
                if enabled {
                    (Some(ceiling), Style::beard(groom, index))
                } else {
                    (None, Style::default())
                }
            } else {
                let index = hair::REGIONS
                    .iter()
                    .position(|r| r.name == source.name)
                    .ok_or("Unknown guide region")?;
                (Some(limits[index]), Style::body(groom, index))
            };
            // For a complete preset upload, explicitly hide disabled beard
            // banks. A selective update can instead retain the dormant pages.
            // The renderer enumerates chunks from the supplied guide count.
            // A styled beard can span extra chunks, so supply its complete
            // expanded banks even when only a body-hair region changed.
            let expanded = beard_index.is_some() && enabled && groom.beard_style != 0;
            if !expanded && preset.is_none() && cap == next[i].limit && style == next[i].style {
                continue;
            }
            let mut bank = Region {
                limit: cap,
                style,
                ..Region::default()
            };
            let (mut positions, mut radii) = (Vec::new(), Vec::new());
            if let Some(limit) = cap {
                if expanded {
                    // Temporary styled buffers are already disposable. Reuse
                    // them instead of copying a second full beard per edit.
                    positions = std::mem::take(&mut source.positions);
                    radii = std::mem::take(&mut source.radii);
                } else {
                    positions = source.positions.clone();
                    radii = source.radii.clone();
                }
                style.apply(source.points, &mut positions, &mut radii, limit);
                hair::trim_guides(source.points, &mut positions, &mut radii, limit)?;
                for curve in positions.chunks_exact(source.points) {
                    if let Some(last) = curve.windows(2).rposition(|pair| pair[0] != pair[1]) {
                        if beard_index.is_some() {
                            bank.arc_mm += length_mm(curve);
                        }
                        bank.strands += 1;
                        bank.points += last as u64 + 2;
                    }
                }
            }
            next[i] = bank;
            staged.push((i, positions, radii));
        }
        if !staged.is_empty() {
            for (i, p, r) in &mut staged {
                std::mem::swap(&mut guides[*i].positions, p);
                std::mem::swap(&mut guides[*i].radii, r);
            }
            let result = if let Some(patch) = preset {
                renderer.replace_groomed_preset(patch, guides)
            } else {
                let dirty: Vec<_> = staged
                    .iter()
                    .map(|(i, ..)| guides[*i].name.as_str())
                    .collect();
                renderer.replace_groom_regions(guides, &dirty)
            };
            for (i, p, r) in staged {
                guides[i].positions = p;
                guides[i].radii = r;
            }
            result?;
            *applied = next;
        }
        let beard_count: u64 = applied
            .iter()
            .zip(guides.iter())
            .filter(|(_, g)| is_beard(&g.name))
            .map(|(r, _)| r.strands)
            .sum();
        let beard_length: f64 = applied.iter().map(|r| r.arc_mm).sum();
        Ok(GroomReport {
            strands: applied.iter().map(|r| r.strands).sum(),
            points: applied.iter().map(|r| r.points).sum(),
            beard_guides: beard_count,
            beard_mean: beard_length / beard_count.max(1) as f64,
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn thumbnail(
        &mut self,
        canvas: web_sys::HtmlCanvasElement,
        revision: u32,
        view: &crate::camera::View,
        cut: Option<(u8, u32, u8)>,
        groom: Option<Groom>,
        body: (f64, [f32; 4]),
    ) -> Result<(), String> {
        let (cm, composition) = body;
        let delta = studio_height(cm)?.delta_m;
        let focus = height::map_height(view.focus_y().ok_or("Missing portrait focus")?, delta);
        self.renderer.thumbnail(
            canvas,
            (revision, (view.zoom as f32).to_bits()),
            cut,
            |renderer| {
                if let Some(style) = groom {
                    let mut applied = self.applied.clone();
                    Self::upload_groom(
                        renderer,
                        &mut self.guides,
                        &mut applied,
                        &style,
                        None,
                        &self.layout,
                    )?;
                }
                renderer.draw_scaled(
                    0.,
                    0.,
                    view.zoom as f32,
                    view.mask,
                    focus,
                    [0., 0.],
                    delta,
                    composition,
                )
            },
        )
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn draw(
        &mut self,
        view: &crate::camera::View,
        cm: f64,
        composition: [f32; 4],
    ) -> Result<(), String> {
        let renderer = &mut self.renderer;
        let focus_y = view.focus_y();
        let delta = studio_height(cm)?.delta_m;
        let sole = (height::SOLE_MM / 1000.) as f32;
        // Regional cameras follow their original anatomical anchor. In the full
        // view the feet stay grounded, with a little extra room for tall builds.
        let (focus, fit) = match focus_y {
            Some(anchor) => (height::map_height(anchor, delta), 1.),
            None => {
                // The fixed camera has 188.7 cm of headroom above the sole.
                // Compress the last 20 cm to 4 cm of screen height, so the
                // silhouette still grows monotonically instead of clipping.
                let cm = cm as f32;
                let fit = (cm - 0.8 * (cm - 180.).max(0.)) / cm;
                // Retain space for the hair above the scalp.
                ((0.865 - sole) / fit + sole, fit)
            }
        };
        use human_body_render::Focus;
        let focus = match view.focus.as_str() {
            "mouth" => Focus::Mouth,
            "leftHand" => Focus::Hand { left: true },
            "rightHand" => Focus::Hand { left: false },
            "feet" => Focus::Feet,
            "leftFoot" => Focus::Foot { left: true },
            "rightFoot" => Focus::Foot { left: false },
            _ => Focus::Height(focus),
        };
        renderer.draw_focused(
            view.yaw as f32,
            view.pitch as f32,
            view.zoom as f32 * fit,
            view.mask,
            focus,
            [view.pan_x as f32, view.pan_y as f32],
            delta,
            composition,
        )
    }
}

pub(super) fn studio_height(cm: f64) -> Result<height::Preview, &'static str> {
    if !(140.0..=200.0).contains(&cm) {
        return Err("Choose a height between 140 and 200 cm");
    }
    height::preview(cm * 10.)
}

fn is_beard(name: &str) -> bool {
    BANKS.contains(&name)
}
fn maximum_beard(guides: &[Hair]) -> f64 {
    guides
        .iter()
        .filter(|g| is_beard(&g.name))
        .flat_map(|g| g.positions.chunks_exact(g.points))
        .map(length_mm)
        .fold(0., f64::max)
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
