//! Mutable surfaces and groom. Fixed anatomy exists only in device buffers.
use crate::design::Groom;
use human_assembly::{
    Assembly, Hair,
    states::{Composition, Presets},
};
use human_body_render::Renderer;
use human_life::{beard, hair, height};

pub(super) struct Body {
    pub(crate) renderer: Renderer,
    presets: Presets,
    beard: BeardSource,
    guides: Vec<Hair>,
    applied: Vec<Region>,
}

pub(super) enum BeardSource {
    Captured(Vec<u8>),
    #[cfg(feature = "generated")]
    Generated(human_procedural::groom::Beard),
}

impl BeardSource {
    #[cfg(feature = "generated")]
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
    strands: u64,
    points: u64,
}

#[derive(Default)]
pub(super) struct GroomReport {
    pub strands: u64,
    pub points: u64,
    pub beard_guides: u64,
    pub beard_mean: f64,
}

impl Body {
    pub(super) fn new(
        renderer: Renderer,
        presets: Presets,
        beard: BeardSource,
        guides: Vec<Hair>,
    ) -> Self {
        Self {
            renderer,
            presets,
            beard,
            applied: vec![Region::default(); guides.len()],
            guides,
        }
    }

    pub(super) fn geometry_bytes(&self) -> u64 {
        self.renderer.geometry_bytes()
    }

    pub(super) fn set_adipose(&mut self, enabled: bool) -> Result<(), String> {
        self.renderer.set_adipose(&mut self.presets, enabled)
    }

    #[cfg(feature = "exterior")]
    pub(super) fn adipose_ready(&self) -> bool {
        self.presets.adipose_ready()
    }

    #[cfg(feature = "exterior")]
    pub(super) fn adipose_rest_ready(&self) -> bool {
        self.presets.adipose_rest_ready()
    }

    #[cfg(feature = "exterior")]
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
        let result = prepare(maximum_beard(&guides)).and_then(|(candidate, groom)| {
            let report = if groom.enabled || groom.trimmed() != 0 {
                Self::upload_groom(
                    &mut self.renderer,
                    &mut guides,
                    &mut applied,
                    &groom,
                    Some(patch),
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
    ) -> Result<GroomReport, String> {
        let Groom {
            limits,
            enabled,
            trim,
            days,
        } = *groom;
        if limits.iter().any(|n| !n.is_finite() || *n < 0.) {
            return Err("Invalid regional lengths".into());
        }
        let ceiling = beard::limit_mm(trim, days)?;
        let mut next = applied.clone();
        let mut staged = Vec::new();
        let mut beard_count = 0u64;
        let mut beard_length = 0.;
        for (i, source) in guides.iter().enumerate() {
            let cap = if is_beard(&source.name) {
                if enabled {
                    let lengths: Vec<_> = source
                        .positions
                        .chunks_exact(source.points)
                        .map(length_mm)
                        .collect();
                    let stats = beard::simulate(&source.name, &lengths, trim, days)?;
                    beard_count += stats.guides as u64;
                    beard_length += stats.mean_mm * stats.guides as f64;
                    Some(ceiling)
                } else {
                    None
                }
            } else {
                let index = hair::REGIONS
                    .iter()
                    .position(|r| r.name == source.name)
                    .ok_or("Unknown guide region")?;
                Some(limits[index])
            };
            // For a complete preset upload, explicitly hide disabled beard
            // banks. A selective update can instead retain the dormant pages.
            if preset.is_none() && cap == next[i].limit {
                continue;
            }
            let mut bank = Region {
                limit: cap,
                ..Region::default()
            };
            let (mut positions, mut radii) = (Vec::new(), Vec::new());
            if let Some(limit) = cap {
                positions.clone_from(&source.positions);
                radii.clone_from(&source.radii);
                hair::trim_guides(source.points, &mut positions, &mut radii, limit)?;
                for curve in positions.chunks_exact(source.points) {
                    if let Some(last) = curve.windows(2).rposition(|pair| pair[0] != pair[1]) {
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
        Ok(GroomReport {
            strands: applied.iter().map(|r| r.strands).sum(),
            points: applied.iter().map(|r| r.points).sum(),
            beard_guides: beard_count,
            beard_mean: beard_length / beard_count.max(1) as f64,
        })
    }

    pub(super) fn draw(&mut self, view: &crate::camera::View, cm: f64) -> Result<(), String> {
        let renderer = &mut self.renderer;
        let focus_y = view.focus_y();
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
            view.yaw as f32,
            view.pitch as f32,
            view.zoom as f32 * fit,
            view.mask,
            focus,
            [view.pan_x as f32, view.pan_y as f32],
            scale,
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
    matches!(name, "Upper lip" | "Jaw and chin" | "Cheeks")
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
