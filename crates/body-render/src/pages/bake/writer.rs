//! Native preprocessing. Each packed draw preserves the exact corner stream
//! of the existing renderer, including position bits and material seam normals.
use super::*;
use crate::pages::fields::{Shading, SurfaceFields};
use crate::pages::{Batch, SurfacePass, privacy_bounds, shorts, split_corners, surfaces};
use std::{fs, path::Path};

struct Writer<'a> {
    output: &'a Path,
    name: &'static str,
    data: Vec<u8>,
    pages: Vec<Draw>,
    chunks: Vec<Chunk>,
}

impl Writer<'_> {
    fn flush(&mut self) -> Result<(), String> {
        if self.pages.is_empty() {
            return Ok(());
        }
        let filename = format!("{}-{:03}.bin", self.name, self.chunks.len());
        fs::write(self.output.join(filename), &self.data).map_err(|e| e.to_string())?;
        self.chunks.push(Chunk {
            bytes: self.data.len(),
            sha256: format!("{:x}", Sha256::digest(&self.data)),
            pages: std::mem::take(&mut self.pages),
        });
        self.data.clear();
        Ok(())
    }

    fn push(&mut self, layer: usize, transparent: bool, batch: &Batch) -> Result<(), String> {
        // Physical pages are rendered in reverse order, but triangles within
        // each draw go forward. Reverse only the pieces of this one batch.
        let pieces = split_corners(batch, MAX_CHUNK, MAX_VERTICES);
        for part in pieces.into_iter().rev() {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = -lo;
            for v in &part.vertices {
                let p = Vec3::new(
                    f32::from_bits(v[0]),
                    f32::from_bits(v[1]),
                    f32::from_bits(v[2]),
                );
                lo = lo.min(p);
                hi = hi.max(p);
            }
            let page = Draw {
                layer,
                transparent,
                vertices: part.vertices.len(),
                triangles: part.indices.len() / 3,
                bounds: [lo.to_array(), hi.to_array()],
            };
            if self.data.len() + page.size() > MAX_CHUNK
                || self.pages.last().is_some_and(|p| p.layer != layer)
            {
                self.flush()?;
            }
            let end = self.data.len() + page.size();
            self.data
                .extend_from_slice(bytemuck::cast_slice(&part.vertices));
            for id in part.indices {
                let local = u16::try_from(id).map_err(|_| "Static index overflow")?;
                self.data.extend_from_slice(&local.to_le_bytes());
            }
            self.data.resize(end, 0);
            self.pages.push(page);
        }
        Ok(())
    }
}

/// Bake the pinned rest geometry without a GPU. All colours must already
/// have been verified and attached by the caller. Publish the manifest last.
pub fn bake_static(body: &Assembly, lod: Lod, output: &Path) -> Result<(), String> {
    bake_with_fields(body, lod, output, None)
}

pub fn bake_with_fields(
    body: &Assembly,
    lod: Lod,
    output: &Path,
    source: Option<&SurfaceFields>,
) -> Result<(), String> {
    if cfg!(target_endian = "big") {
        return Err("Static anatomy must be baked on a little-endian machine".into());
    }
    let procedural = source.is_some_and(|s| !s.frames.is_empty());
    if procedural {
        // Fixed colours come from shader programs and constants. Editable
        // materials are validated in their own pinned stream.
        lod.validate_topology(body)?;
    } else {
        lod.validate(body)?;
    }
    let names = layer_names(body);
    if body.state_key().is_some() || names.len() != 25 || body.hair.len() != 22 {
        return Err("Expected the original rest assembly".into());
    }
    let strands = body.hair.iter().map(|h| h.anchors.len()).sum::<usize>();
    let points = body.hair.iter().map(|h| h.positions.len()).sum::<usize>();
    if strands != 204_380
        || points != 1_433_542
        || body.hair.iter().any(|h| {
            h.points < 2
                || h.positions.len() != h.anchors.len() * h.points
                || h.positions
                    .chunks_exact(h.points)
                    .any(|g| g[h.points - 1] == g[h.points - 2])
        })
    {
        return Err("Expected the complete untrimmed rest groom".into());
    }
    let [lo, hi] = privacy_bounds(body)?;
    let mut garment = Batch::default();
    shorts::build(&mut garment, body, lo, hi)?;
    // Two 24-byte vertices per untrimmed guide point, six local u16 indices
    // per segment. The pinned rest groom fits each ribbon chunk in 16 bits.
    if body.hair.iter().any(|h| {
        2 * h.points * h.anchors.len().min(crate::pages::fibres::CHUNK_GUIDES) > MAX_VERTICES
    }) {
        return Err("Unexpected rest guide dimensions".into());
    }
    let mut geometry_bytes = garment.size() + 48 * points + 12 * (points - strands);
    fs::create_dir_all(output).map_err(|e| e.to_string())?;
    let mut writer = Writer {
        output,
        name: name(lod),
        data: Vec::with_capacity(MAX_CHUNK),
        pages: vec![],
        chunks: vec![],
    };
    surfaces(
        body,
        &names,
        SurfacePass::All,
        Shading::for_bake(source),
        &human_skin::PaletteCache::default(),
        |bit, transparent, batch| {
            let layer = bit.trailing_zeros() as usize;
            if preset_layer(&names[layer]) {
                geometry_bytes += batch.size();
                Ok(())
            } else {
                writer.push(layer, transparent, batch)
            }
        },
    )?;
    writer.flush()?;
    geometry_bytes += writer.chunks.iter().map(|chunk| chunk.bytes).sum::<usize>();
    let layers = names
        .iter()
        .map(|name| {
            let group = body.meshes.iter().filter(|m| &m.layer == name);
            Layer {
                name: name.clone(),
                meshes: group.clone().count(),
                vertices: group.clone().map(|m| m.vertices.len()).sum(),
                triangles: group.map(|m| m.triangles.len()).sum(),
            }
        })
        .collect();
    let manifest = Document {
        version: if procedural {
            PROCEDURAL_VERSION
        } else if source.is_some() {
            SURFACE_VERSION
        } else {
            VERSION
        },
        lod: name(lod).to_owned(),
        inventory: Inventory {
            layers,
            regions: body.hair.len(),
            strands,
            points,
            geometry_bytes: geometry_bytes as u64,
            upgraded: lod.topology().2,
            sampled_skin: true,
            sampled_tissues: !procedural,
        },
        chunks: writer.chunks,
        scalp: source
            .and_then(|s| s.scalp.as_ref())
            .map(|s| s.coefficients())
            .unwrap_or_default(),
        frames: source.map(|s| s.frames.clone()).unwrap_or_default(),
        editable: source.map(|s| s.editable.clone()).unwrap_or_default(),
    };
    let json = serde_json::to_string(&manifest).map_err(|e| e.to_string())?;
    BakeManifest::parse(&json, lod)?;
    fs::write(output.join(format!("{}.json", name(lod))), json).map_err(|e| e.to_string())
}
