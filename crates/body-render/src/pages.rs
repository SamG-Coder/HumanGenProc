mod adipose;
pub(super) mod bake;
pub(super) mod contact;
pub(super) mod detail;
mod fibres;
pub(super) mod fields;
#[cfg(not(target_arch = "wasm32"))]
mod grain;
pub(super) mod haircut;
mod head_hair;
mod polygon_normals;
use fields::{Corrections, Shading};
#[cfg(not(target_arch = "wasm32"))]
mod limbus;
mod ocular;
pub(super) mod optics;
mod shorts;
mod tissue;
#[cfg(not(target_arch = "wasm32"))]
mod tissue_program;

use glam::Vec3;
use human_assembly::{Assembly, Hair, Mesh};
use std::collections::BTreeSet;
use wgpu::{self as gpu, util::DeviceExt};

pub const HAIR: u32 = 1 << 25;
pub const ALL: u32 = (HAIR << 1) - 1;

pub fn layer_names(body: &Assembly) -> Vec<String> {
    body.meshes
        .iter()
        .map(|m| m.layer.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

#[derive(Clone)]
pub struct Page {
    pub(super) head_visible: bool,
    pub(super) head_indices: Option<gpu::Buffer>,
    fibre: Option<(usize, usize)>,
    pub(super) walk_roots: Option<std::sync::Arc<[u32]>>,
    pub baked: Option<bake::Slice>,
    pub vertex: gpu::Buffer,
    pub index: gpu::Buffer,
    pub index_format: gpu::IndexFormat,
    pub count: u32,
    pub bit: u32,
    pub transparent: bool,
}

// Interleaved position, direction, linear RGBA and material parameters.
// Alpha encodes material class in the vertex buffer. The output is always opaque.
fn pack_component(v: f32) -> u8 {
    (v * 127.).round() as i8 as u8
}

fn vertex(p: [f32; 3], n: Vec3, colour: [u8; 4], surface: [u8; 4]) -> [u32; 6] {
    let [x, y, z] = p.map(f32::to_bits);
    let [a, b, c] = n.to_array().map(pack_component);
    [
        x,
        y,
        z,
        u32::from_ne_bytes([a, b, c, 0]),
        u32::from_ne_bytes(colour),
        u32::from_ne_bytes(surface),
    ]
}

fn colour(layer: &str) -> [u8; 4] {
    let c = match layer.split_whitespace().next().unwrap_or_default() {
        "T01" => [90, 156, 175],
        "T02" => [226, 151, 46],
        "T03" => [122, 145, 177],
        "T04" => [168, 33, 26],
        "T05" => [116, 8, 19],
        "T06" => [21, 130, 109],
        "T07" => [235, 165, 77],
        "T08" => [134, 48, 61],
        "T09" => [111, 133, 147],
        "T10" => [151, 120, 102],
        "T11" | "T12" => [170, 211, 210],
        _ => [213, 184, 142],
    };
    [c[0], c[1], c[2], 255]
}

const LIMIT: usize = 32 * 1024 * 1024;
#[derive(Default)]
struct Batch {
    vertices: Vec<[u32; 6]>,
    indices: Vec<u32>,
}
// The widest portrait is centred at 1.598 m with a 168 mm half-height.
// Keep a guard band for vertical face and neck deformation. Test all three
// corners so triangles crossing the lower edge remain in the portrait.
const HEAD_MIN: f32 = 1.40;

impl Batch {
    fn portrait_indices(&self, device: &gpu::Device, bit: u32) -> (bool, Option<gpu::Buffer>) {
        if !cfg!(target_arch = "wasm32") || bit & ((1 << 19) | (3 << 21)) == 0 {
            return (bit != 0, None);
        }
        let above = |i: u32| f32::from_bits(self.vertices[i as usize][1]) >= HEAD_MIN;
        let indices: Vec<_> = self
            .indices
            .chunks_exact(3)
            .filter(|tri| tri.iter().copied().any(above))
            .flatten()
            .copied()
            .collect();
        if indices.is_empty() || indices.len() == self.indices.len() {
            return (!indices.is_empty(), None);
        }
        (
            true,
            Some(device.create_buffer_init(&gpu::util::BufferInitDescriptor {
                label: Some("Portrait triangles"),
                usage: gpu::BufferUsages::INDEX,
                contents: bytemuck::cast_slice(&indices),
            })),
        )
    }

    fn flush(&mut self, device: &gpu::Device, out: &mut Vec<Page>, bit: u32) {
        if self.indices.is_empty() {
            return;
        }
        out.push(self.upload(device, bit, false));
        self.vertices.clear();
        self.indices.clear();
    }

    fn upload(&self, device: &gpu::Device, bit: u32, transparent: bool) -> Page {
        let upload = |usage, contents: &[u8]| {
            device.create_buffer_init(&gpu::util::BufferInitDescriptor {
                label: Some("Assembly page"),
                usage: page_usage(usage),
                contents,
            })
        };
        // Ribbon chunks have independent, local index domains. Keep the
        // original u32 path for any future groom with more points per strand.
        let (index, index_format) = if bit == HAIR && self.vertices.len() <= (1 << 16) {
            let compact: Vec<u16> = self
                .indices
                .iter()
                .map(|&i| u16::try_from(i).expect("valid local ribbon index"))
                .collect();
            (
                upload(gpu::BufferUsages::INDEX, bytemuck::cast_slice(&compact)),
                gpu::IndexFormat::Uint16,
            )
        } else {
            (
                upload(
                    gpu::BufferUsages::INDEX,
                    bytemuck::cast_slice(&self.indices),
                ),
                gpu::IndexFormat::Uint32,
            )
        };
        let (head_visible, head_indices) = self.portrait_indices(device, bit);
        Page {
            head_visible,
            head_indices,
            fibre: None,
            walk_roots: None,
            baked: None,
            vertex: upload(
                if bit == 0 {
                    gpu::BufferUsages::VERTEX | gpu::BufferUsages::STORAGE
                } else {
                    gpu::BufferUsages::VERTEX
                },
                bytemuck::cast_slice(&self.vertices),
            ),
            index,
            index_format,
            count: self.indices.len() as u32,
            bit,
            transparent,
        }
    }

    fn size(&self) -> usize {
        self.vertices.len() * size_of::<[u32; 6]>() + self.indices.len() * 4
    }
}

#[derive(Default)]
pub(crate) struct Display {
    pub detail: Option<detail::SkinDetail>,
    jaw: detail::Weights,
    pub edits: Vec<Corrections>,
    pub scalp: Option<human_procedural::scalp::Scalp>,
    contacts: Vec<contact::Contact>,
    adipose: Option<adipose::Layer>,
    skin: human_skin::PaletteCache,
}

impl Display {
    pub(crate) fn bind_detail(
        &mut self,
        body: &Assembly,
        detail: Option<detail::SkinDetail>,
    ) -> Result<(), String> {
        self.jaw = detail::Weights::bind(detail.as_ref(), body)?;
        self.detail = detail;
        Ok(())
    }

    pub fn bind(body: &Assembly, edits: Vec<Corrections>) -> Result<Self, String> {
        let contacts = if edits.is_empty() {
            vec![]
        } else {
            contact::bind(body)?
        };
        Ok(Self {
            edits,
            contacts,
            ..Self::default()
        })
    }
}

impl crate::Renderer {
    /// Switch between rest and fat captures of the same detail level only.
    /// Callers must retain all mesh metadata, plus geometry for the four
    /// moving meshes. Build the whole replacement before publishing either
    /// the new guard or its corresponding anatomy.
    pub fn replace_preset(&mut self, body: &Assembly) -> Result<(), String> {
        self.replace_groomed_preset(body, &body.hair)
    }

    /// Upload the final, possibly trimmed banks in the same transaction as
    /// the requested editable layers. No untrimmed intermediate GPU pages are built.
    pub fn replace_groomed_preset(&mut self, body: &Assembly, hair: &[Hair]) -> Result<(), String> {
        self.require_ready()?;
        if hair.len() != body.hair.len()
            || hair.iter().zip(&body.hair).any(|(bank, original)| {
                // Only the procedural beard changes its sampling stride.
                // Fibre upload still validates each root and point buffer.
                let styled = matches!(bank.name.as_str(), "Cheeks" | "Jaw and chin" | "Upper lip")
                    && matches!(bank.points, 13 | 21);
                bank.name != original.name || (!styled && bank.points != original.points)
            })
        {
            return Err("Mismatched composition guide banks".into());
        }
        let bounds = privacy_bounds(body)?;
        let jaw = detail::Weights::bind(self.display.detail.as_ref(), body)?;
        let pages = build_groomed_pages(
            &self.device,
            body,
            hair,
            Some(&self.pages),
            &self.display,
            &jaw,
        )?;
        // Stage the new scalp together with the garment so a failed fit
        // cannot mix a previous haircut with the new body.
        let haircut = haircut::Haircut::bind(body, &self.display)?;
        if let Some(layer) = &mut self.display.adipose {
            layer.key = body.state_key();
        }
        self.display.jaw = jaw;
        self.haircut = haircut;
        self.pages = pages;
        self.recorded.set_state(body.state_key());
        self.bounds = bounds;
        Ok(())
    }
}

// The four pinned fat-state meshes occupy three complete, exclusive layers.
// Keeping page order identical matters for blended materials and fibres.
fn preset_layer(name: &str) -> bool {
    matches!(name.split_whitespace().next(), Some("T02" | "T09" | "T11"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SurfacePass {
    All,
    Editable,
    Exterior,
    Adipose,
}

impl SurfacePass {
    fn includes(self, name: &str) -> bool {
        match self {
            Self::All => true,
            Self::Editable => preset_layer(name),
            Self::Exterior => preset_layer(name) && !name.starts_with("T02 "),
            Self::Adipose => name.starts_with("T02 "),
        }
    }
}

pub(super) fn build_pages(
    device: &gpu::Device,
    body: &Assembly,
    resident: Option<&[Page]>,
    display: &Display,
) -> Result<Vec<Page>, String> {
    build_groomed_pages(device, body, &body.hair, resident, display, &display.jaw)
}

fn build_groomed_pages(
    device: &gpu::Device,
    body: &Assembly,
    hair: &[Hair],
    resident: Option<&[Page]>,
    display: &Display,
    jaw: &detail::Weights,
) -> Result<Vec<Page>, String> {
    if resident.is_none() && human_assembly::editable::is_sparse(body) {
        return Err("Editable geometry requires a complete static upload".into());
    }
    if resident.is_some() && body.state_key().is_some_and(|key| !key.starts_with("fat/")) {
        return Err("Static anatomy requires a rest composition".into());
    }
    let names = layer_names(body);
    if names.len() != 25 || body.meshes.len() != 2164 || body.hair.len() != 22 {
        return Err("Expected the complete Blender assembly".into());
    }
    let [lo, hi] = privacy_bounds(body)?;
    let mut pages = vec![];
    let mut batch = Batch::default();
    let pass = if resident.is_none() {
        SurfacePass::All
    } else if display.adipose.as_ref().is_some_and(|layer| !layer.enabled) {
        SurfacePass::Exterior
    } else {
        SurfacePass::Editable
    };
    surfaces(
        body,
        &names,
        pass,
        Shading::for_state(body, &display.edits)?
            .with_display(display)
            .with_jaw(jaw),
        &display.skin,
        |bit, transparent, part| {
            pages.push(part.upload(device, bit, transparent));
            Ok(())
        },
    )?;
    if let Some(existing) = resident {
        for (k, _) in names
            .iter()
            .enumerate()
            .filter(|(_, name)| !preset_layer(name))
        {
            let bit = 1 << k;
            pages.extend(existing.iter().filter(|p| p.bit == bit).cloned());
        }
        pages.sort_by_key(|page| page.bit);
    }
    fibres::upload(device, hair, &mut pages, &mut batch, jaw)?;
    // Keep the fitted garment independent of every layer toggle.
    shorts::build(&mut batch, body, lo, hi)?;
    batch.flush(device, &mut pages, 0);
    Ok(pages)
}

// The cold renderer and native baker must visit exactly the same material
// seams, page boundaries and translucent draws. Borrow one batch at a time.
fn surfaces(
    body: &Assembly,
    names: &[String],
    pass: SurfacePass,
    shading: Shading,
    cache: &human_skin::PaletteCache,
    mut emit: impl FnMut(u32, bool, &Batch) -> Result<(), String>,
) -> Result<(), String> {
    let mut batch = Batch::default();
    let mut flush = |batch: &mut Batch, bit: u32, transparent: bool| -> Result<(), String> {
        if !batch.indices.is_empty() {
            emit(bit, transparent, batch)?;
            batch.vertices.clear();
            batch.indices.clear();
        }
        Ok(())
    };
    let skin = body
        .skin_attributes
        .as_ref()
        .filter(|_| pass != SurfacePass::Adipose)
        .map(|samples| cache.get(samples))
        .transpose()?;
    let compact = human_assembly::editable::is_sparse(body);
    let mut total = 0;
    let mut render_total = 0;
    let bases: Vec<_> = body
        .meshes
        .iter()
        .map(|m| {
            let offset = total;
            // The T02 rest topology and samples stay resident after its first
            // upload. A later exterior edit may omit just its posed positions.
            if !compact || !m.triangles.is_empty() {
                total += 3 * m.original_vertices * m.original_slots;
            }
            if !m.vertices.is_empty() && m.original_vertices != m.vertices.len() {
                let start = render_total;
                render_total += 3 * m.vertices.len() * m.materials.len();
                (start, true)
            } else {
                (offset, false)
            }
        })
        .collect();
    if body
        .tissue_attributes
        .as_ref()
        .is_some_and(|b| b.len() != total)
    {
        return Err("Unexpected tissue colour payload length".to_owned());
    }
    if render_total != 0
        && body
            .render_tissue_attributes
            .as_ref()
            .is_some_and(|b| b.len() != render_total)
    {
        return Err("Unexpected render tissue payload length".to_owned());
    }
    for (k, name) in names.iter().enumerate() {
        let bit = 1 << k;
        if !pass.includes(name) {
            continue;
        }
        for (id, mesh) in body
            .meshes
            .iter()
            .enumerate()
            .filter(|(_, m)| &m.layer == name)
        {
            if pass != SurfacePass::All
                && (mesh.vertices.len() != mesh.original_vertices
                    || mesh.triangles.len() != mesh.original_triangles)
            {
                return Err(format!("Missing preset geometry for {}", mesh.name));
            }
            let mut fields = shading.for_mesh(id, mesh)?;
            if !shading.contacts.is_empty() && name.starts_with("T02 ") {
                fields.fitted = Some(contact::project(
                    shading.contacts,
                    mesh,
                    &body.meshes[1652].vertices,
                )?);
            }
            // Deform the editable layers after the contact correction. This same
            // field is used for their static neighbours during the native bake.
            // The bone layers and the independently registered brain never enter it.
            if let Some(scalp) = shading.scalp
                && matches!(name.split_once(' '), Some(("T02" | "T09", _)))
            {
                for (i, &original) in mesh.vertices.iter().enumerate() {
                    let position = fields.fitted.as_ref().map_or(original, |p| p[i]);
                    let mapped = scalp.map(position);
                    if mapped != position {
                        fields.fitted.get_or_insert_with(|| mesh.vertices.clone())[i] = mapped;
                    }
                }
            }
            if fields.fitted.is_none() {
                fields.fitted = ocular::lid::fitted(mesh);
            }
            let eyes = ocular::colours(mesh, fields.opacity);
            let palette = if name.starts_with("T09") {
                skin
            } else {
                eyes.as_deref()
            };
            let transparent = palette
                .is_some_and(|colours| colours.first().is_some_and(|(c, _)| matches!(c[3], 2 | 5)));
            if transparent {
                flush(&mut batch, bit, false)?;
            }
            let (offset, upgraded) = bases[id];
            let attrs = if upgraded {
                body.render_tissue_attributes.as_deref()
            } else {
                body.tissue_attributes
                    .as_deref()
                    .filter(|_| mesh.original_slots == mesh.materials.len())
            };
            let mut part = prepare(mesh, palette, attrs, offset, fields)?;
            if id == 1652
                && let Some(detail) = shading.detail
            {
                detail.apply(
                    mesh,
                    &mut part,
                    shading.jaw.ok_or("Missing detail binding")?,
                )?;
            }
            if id == 57 && body.state_key().is_none_or(|s| s.starts_with("fat/")) {
                contact::stamp_skin_ids(body, &mut part)?;
                if let Some(detail) = shading.detail {
                    detail.apply_adipose(body, &mut part)?;
                    shading
                        .jaw
                        .ok_or("Missing adipose binding")?
                        .adipose(&mut part)?;
                }
            }
            for chunk in partition(part, LIMIT) {
                if chunk.size() > LIMIT {
                    return Err("Object exceeds a 32 MiB page".into());
                }
                if batch.size() + chunk.size() > LIMIT {
                    flush(&mut batch, bit, transparent)?;
                }
                let base = batch.vertices.len() as u32;
                batch.vertices.extend(chunk.vertices);
                batch
                    .indices
                    .extend(chunk.indices.into_iter().map(|i| base + i));
            }
            if transparent {
                flush(&mut batch, bit, true)?;
            }
        }
        flush(&mut batch, bit, false)?;
    }
    Ok(())
}

pub(super) fn privacy_bounds(body: &Assembly) -> Result<[[f32; 3]; 2], String> {
    let corners = body
        .meshes
        .iter()
        .find(|m| m.layer.starts_with("T09"))
        .and_then(|m| m.vertices.get(..8))
        .ok_or("Missing protection landmarks")?;
    validate_bounds(corners)
}

fn validate_bounds(corners: &[[f32; 3]]) -> Result<[[f32; 3]; 2], String> {
    if corners.len() != 8 || !corners.iter().copied().all(inside_guard) {
        return Err("Pose outside protected capture space".into());
    }
    let low = corners
        .iter()
        .map(|v| Vec3::from(*v))
        .reduce(Vec3::min)
        .unwrap();
    let high = corners
        .iter()
        .map(|v| Vec3::from(*v))
        .reduce(Vec3::max)
        .unwrap();
    if (high - low).cmplt(Vec3::new(0.32, 0.30, 0.26)).any() {
        return Err("Undersized privacy replacement".into());
    }
    // The transform from Blender XYZ to XZ(-Y) reverses the final bit.
    for (i, v) in corners.iter().enumerate() {
        for (axis, bit) in [1, 4, 2].into_iter().enumerate() {
            let expected = if (i & bit != 0) ^ (axis == 2) {
                high[axis]
            } else {
                low[axis]
            };
            if (expected - v[axis]).abs() > 0.00001 {
                return Err("Invalid privacy replacement topology".into());
            }
        }
    }
    Ok([low.to_array(), high.to_array()])
}

pub(super) fn inside_guard([x, y, z]: [f32; 3]) -> bool {
    x.abs() < 0.238 && (0.52..1.10).contains(&y) && z.abs() < 0.24
}

type Sample = human_skin::PackedSample;

// Weight by corner angle rather than face area. A large triangle at the edge
// of an anatomical crease should not dominate its smaller neighbours.
fn smooth_normals(mesh: &Mesh) -> Vec<Vec3> {
    let mut normals = vec![Vec3::ZERO; mesh.vertices.len()];
    for face in &mesh.triangles {
        let [a, b, c] = face.map(|i| Vec3::from(mesh.vertices[i as usize]));
        let (ab, ac) = (b - a, c - a);
        let cross = ab.cross(ac);
        let area = cross.length();
        if area == 0. {
            continue;
        }
        let n = cross / area;
        let alpha = area.atan2(ab.dot(ac));
        let beta = area.atan2((-ab).dot(c - b));
        let gamma = (std::f32::consts::PI - alpha - beta).max(0.);
        for (&i, weight) in face.iter().zip([alpha, beta, gamma]) {
            normals[i as usize] += n * weight;
        }
    }
    for normal in &mut normals {
        *normal = normal.try_normalize().unwrap_or(Vec3::Z);
    }
    normals
}

fn prepare(
    mesh: &Mesh,
    palette: Option<&[Sample]>,
    attributes: Option<&[u8]>,
    offset: usize,
    fields: fields::Inputs<'_>,
) -> Result<Batch, String> {
    if palette.is_some_and(|p| p.len() != mesh.vertices.len()) {
        return Err(format!("Surface count mismatch on {}", mesh.name));
    }
    let positions = fields.fitted.as_deref().unwrap_or(&mesh.vertices);
    let normals = if fields.fitted.is_some() {
        // A changed extrusion also changes the incident surface normals.
        let mut normals = polygon_normals::smooth_at(mesh, positions)?;
        fields::apply(&mut normals, fields.codes.unwrap_or_default(), true)?;
        normals
    } else if let Some(codes) = fields.codes {
        fields::smooth(mesh, codes)?
    } else if mesh.normals.is_empty() {
        smooth_normals(mesh)
    } else {
        if mesh.normals.len() != mesh.vertices.len() {
            return Err("Inconsistent normal count".into());
        }
        mesh.normals.iter().copied().map(Vec3::from).collect()
    };
    let mut part = Batch {
        vertices: Vec::with_capacity(mesh.vertices.len()),
        indices: Vec::with_capacity(mesh.triangles.len() * 3),
    };
    let fallback = (colour(&mesh.layer), [140, 255, 0, 0]);
    let slots: Vec<_> = mesh
        .materials
        .iter()
        .map(|s| s.as_deref().and_then(tissue::surface))
        .collect();
    #[cfg(not(target_arch = "wasm32"))]
    let program = fields
        .frame
        .map(|frame| tissue_program::Program::new(mesh, frame, fields.cage))
        .transpose()?;
    // Preserve shared normals while splitting only vertices at material seams.
    // Index by the original polygon's slot, never by triangle order.
    let mut remap = vec![u32::MAX; mesh.vertices.len() * slots.len()];
    for (face, &polygon) in mesh.triangles.iter().zip(&mesh.polygon_indices) {
        let slot = mesh.material_slots[polygon as usize] as usize;
        let material = slots[slot];
        for &id in face {
            let i = id as usize;
            let index = &mut remap[i * slots.len() + slot];
            if *index == u32::MAX {
                let (c, params) =
                    // T02 comprises two equal shells. Each has its own eight box corners.
                    if (mesh.layer.starts_with("T09") && i < 8)
                        || (mesh.layer.starts_with("T02") && (i < 8 || (133099..133107).contains(&i))) {
                        ([0; 4], [0; 4])
                    } else if let Some(p) = palette {
                        let (colour, roughness) = p[i];
                        if colour[3] == 5 {
                            (colour, [54, 255, 0, roughness])
                        } else {
                            (colour, [roughness, 255, 0, 0])
                        }
                    } else if let Some((mut rgba, params)) = material {
                        #[cfg(not(target_arch = "wasm32"))]
                        let instruction = program.as_ref().and_then(|p| p.code(slot, i, params[0]));
                        #[cfg(target_arch = "wasm32")]
                        let instruction = None;
                        if let Some(code) = instruction {
                            code
                        } else {
                            if let Some(bytes) = attributes {
                                rgba[..3].copy_from_slice(&tissue::rgb(bytes, offset, mesh.vertices.len(), slot, i));
                            }
                            (rgba, params)
                        }
                    } else {
                        fallback
                    };
                *index = part.vertices.len() as u32;
                let mut packed = vertex(positions[i], normals[i], c, params);
                // Only these two original arm strips intersect the guard
                // at high compositions. The extractor verifies membership
                // against the source groups. Preserve their hand surfaces.
                if c[3] == 1
                    && mesh.layer.starts_with("T09 ")
                    && matches!(i, 5265..=6362 | 43578..=44937)
                {
                    packed[3] |= 127 << 24;
                }
                part.vertices.push(packed);
            }
            part.indices.push(*index);
        }
    }
    Ok(part)
}

// Split large tessellated objects at triangle boundaries. Never truncate an index
// buffer or recompute a normal at a page seam.
fn partition(part: Batch, limit: usize) -> Vec<Batch> {
    if part.size() <= limit {
        return vec![part];
    }
    split_corners(&part, limit, usize::MAX)
}

fn split_corners(part: &Batch, limit: usize, max_vertices: usize) -> Vec<Batch> {
    let vertex_bytes = size_of::<[u32; 6]>();
    let mut chunks = Vec::new();
    let mut chunk = Batch::default();
    let mut local = vec![u32::MAX; part.vertices.len()];
    let mut touched = Vec::new();
    for face in part.indices.chunks_exact(3) {
        let extra = face
            .iter()
            .filter(|&&id| local[id as usize] == u32::MAX)
            .count();
        if chunk.vertices.len() + extra > max_vertices
            || (chunk.vertices.len() + extra) * vertex_bytes + (chunk.indices.len() + 3) * 4 > limit
        {
            chunks.push(std::mem::take(&mut chunk));
            for i in touched.drain(..) {
                local[i] = u32::MAX;
            }
        }
        for &id in face {
            let i = id as usize;
            if local[i] == u32::MAX {
                local[i] = chunk.vertices.len() as u32;
                chunk.vertices.push(part.vertices[i]);
                touched.push(i);
            }
            chunk.indices.push(local[i]);
        }
    }
    chunks.push(chunk);
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires private Blender assembly, beard banks, fat capture and wgpu"]
    fn sparse_preset_matches_cold_render_and_rolls_back_on_error() {
        use crate::Renderer;
        use std::fs;
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let mut body = human_assembly::load_reader(
            &fs::read_to_string(dir.join("assembly/manifest.json")).unwrap(),
            fs::File::open(dir.join("assembly/data.bin")).unwrap(),
        )
        .unwrap();
        body.skin_attributes = Some(fs::read(dir.join("skin/attributes.bin")).unwrap().into());
        body.tissue_attributes = Some(fs::read(dir.join("tissue/attributes.bin")).unwrap());
        let render = |r: &mut Renderer| {
            r.draw(0.75, 0.15, 1., ALL).unwrap();
            r.read_rgba().unwrap()
        };
        let mut live = pollster::block_on(Renderer::native(480, 800, &body)).unwrap();
        let rest = render(&mut live);
        let names = layer_names(&body);
        let fixed = live
            .pages
            .iter()
            .find(|p| {
                p.bit != 0
                    && p.bit != HAIR
                    && !preset_layer(&names[p.bit.trailing_zeros() as usize])
            })
            .unwrap()
            .clone();

        let mut presets = human_assembly::states::Presets::capture(&body).unwrap();
        let bytes = fs::read(dir.join("fat/32.bin")).unwrap();
        human_assembly::states::apply(&mut body, "fat/32", &bytes).unwrap();
        let expected = render(&mut pollster::block_on(Renderer::native(480, 800, &body)).unwrap());
        assert!(rest != expected);
        presets.take_samples(&mut body);
        let (patch, _) = presets.stage("fat/32", &bytes, &[]).unwrap();
        let started = std::time::Instant::now();
        live.replace_preset(patch).unwrap();
        println!("Preset GPU upload submission {:?}", started.elapsed());
        assert!(
            live.pages
                .iter()
                .any(|p| p.vertex == fixed.vertex && p.index == fixed.index)
        );
        assert_eq!(live.bounds, privacy_bounds(&body).unwrap());
        assert!(render(&mut live) == expected);

        body.meshes
            .iter_mut()
            .find(|m| m.layer.starts_with("T11"))
            .unwrap()
            .triangles
            .clear();
        assert!(live.replace_preset(&body).is_err());
        assert!(render(&mut live) == expected);

        // Compare the previous two uploads with one atomic upload. Include
        // active beard banks and a fully clipped bank between other fibres.
        let beard = fs::read(dir.join("beard/guides.bin")).unwrap();
        let (_, mut styled) = presets.stage("fat/32", &bytes, &beard).unwrap();
        let chest = styled.iter_mut().find(|bank| bank.name == "Chest").unwrap();
        for strand in chest.positions.chunks_exact_mut(chest.points) {
            strand.fill(strand[0]);
        }
        live.replace_groom(&styled).unwrap();
        let groomed = render(&mut live);
        assert!(groomed != expected);
        let (patch, _) = presets.stage("", &[], &[]).unwrap();
        live.replace_preset(patch).unwrap();
        assert!(render(&mut live) == rest);
        let (patch, _) = presets.stage("fat/32", &bytes, &[]).unwrap();
        live.replace_groomed_preset(patch, &styled).unwrap();
        assert!(render(&mut live) == groomed);

        // A bad final bank fails after the replacement meshes have been
        // prepared. Keep both the previous privacy bounds and pixels.
        let (patch, _) = presets.stage("", &[], &[]).unwrap();
        let previous_bounds = live.bounds;
        styled.last_mut().unwrap().radii.pop().unwrap();
        assert!(live.replace_groomed_preset(patch, &styled).is_err());
        assert_eq!(live.bounds, previous_bounds);
        assert!(render(&mut live) == groomed);
        live.replace_preset(patch).unwrap();
        assert!(render(&mut live) == rest);
    }

    #[test]
    fn malformed_privacy_box_is_rejected() {
        let mut points: [[f32; 3]; 8] = std::array::from_fn(|i| {
            [
                if i & 1 == 0 { -0.19 } else { 0.19 },
                if i & 4 == 0 { 0.61 } else { 0.95 },
                if i & 2 == 0 { 0.14 } else { -0.17 },
            ]
        });
        assert!(validate_bounds(&points).is_ok());
        assert!(validate_bounds(&points[..7]).is_err());
        assert!(validate_bounds(&[points[0]; 8]).is_err());
        points.swap(2, 3);
        assert!(validate_bounds(&points).is_err());
        points.swap(2, 3);
        points[1][2] = f32::NAN;
        assert!(validate_bounds(&points).is_err());
    }

    #[test]
    fn split_preserves_every_corner() {
        let part = Batch {
            vertices: (0..5).map(|id| [id; 6]).collect(),
            indices: vec![0, 1, 2, 2, 1, 3, 3, 4, 2],
        };
        let expected = part.indices.clone();
        let chunks = partition(part, 84);
        assert_eq!(chunks.len(), 3);
        let mut actual = vec![];
        for batch in chunks {
            assert_eq!(batch.vertices.len(), 3);
            actual.extend(batch.indices.iter().map(|&i| batch.vertices[i as usize][0]));
        }
        assert_eq!(actual, expected);
    }

    #[test]
    fn material_seams_keep_normals_and_original_polygon_order() {
        let mesh = Mesh {
            name: "test".into(),
            layer: "T04".into(),
            original_vertices: 4,
            original_triangles: 2,
            original_slots: 2,
            vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [1., 1., 0.]],
            triangles: vec![[0, 1, 2], [2, 1, 3]],
            polygon_indices: vec![1, 0],
            material_slots: vec![0, 1],
            materials: vec![Some("Ivory".into()), Some("Tissue   |   Cord".into())],
            normals: vec![],
        };
        let data: Vec<u8> = (0..30).collect();
        let part = prepare(&mesh, None, Some(&data), 6, fields::Inputs::default()).unwrap();
        assert_eq!(part.vertices.len(), 6);
        for (i, pixel) in part.vertices.iter().enumerate() {
            assert_eq!(pixel[3].to_ne_bytes(), [0, 0, 127, 0]);
            let start = [18, 21, 24, 12, 9, 15][i];
            assert_eq!(pixel[4].to_ne_bytes()[..3], data[start..start + 3]);
        }
    }
}

// Only the opt-in native writer reads pages back. Keep ordinary buffer usage intact.
fn page_usage(usage: gpu::BufferUsages) -> gpu::BufferUsages {
    if cfg!(all(
        feature = "native-exterior",
        not(target_arch = "wasm32")
    )) {
        usage | gpu::BufferUsages::COPY_SRC
    } else {
        usage
    }
}
