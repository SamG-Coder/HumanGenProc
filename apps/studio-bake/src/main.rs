//! Build a private, read-only web distribution. No original DCC tooling
//! or study folders are needed after the initial source pack was verified.
//!
//! Fit only the calibrated head while retaining the standard archive format
//!
//!     human-studio-bake controls.hgp fitted --calibrate-normals fields.hgf --fit-head
//!
//! Build the experimental archive separately, then install a generated host
//!
//!     human-studio-bake controls.hgp experiment --generated --calibrate-normals fields.hgf --fit-head
//!     human-studio-bake --web-only experiment --generated
//!
//! With the exterior host, add independently compressed T02 streams
//!
//!     human-studio-bake --web-only experiment --generated --split-adipose
//!
//! Omit --fit-head to keep the original geometry. The experimental archive
//! omits captured grooming. All fixed pages remain available for comparison.
mod eyes;
mod generated;
mod materials;
mod split;
use generated::WebMode;
use human_assembly::{beard, editable, load_reader, quality, states};
use human_body_render::{BakeManifest, Lod, SurfaceFields, bake_with_fields};
use human_capture_codec::{ControlPoints, Kind, PageStats, Segment, decode, encode, encode_pages};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Source = ZipArchive<File>;

fn read(source: &mut Source, name: &str, limit: usize) -> Result<Vec<u8>> {
    let mut stream = source.by_name(name)?;
    if stream.size() > limit as u64 || stream.compression() != CompressionMethod::Stored {
        return Err(format!("Invalid size or format of {name}").into());
    }
    let mut bytes = Vec::with_capacity(stream.size() as usize);
    stream.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn verified(source: &mut Source, name: &str, size: usize, digest: &str) -> Result<Vec<u8>> {
    let bytes = read(source, name, size)?;
    if bytes.len() != size || format!("{:x}", Sha256::digest(&bytes)) != digest {
        return Err(format!("Unknown sample data in {name}").into());
    }
    Ok(bytes)
}

fn compressed(raw: &[u8], layout: &[Segment]) -> Result<Vec<u8>> {
    let bytes = encode(raw, layout)?;
    if decode(&bytes, raw.len())? != raw {
        return Err("The compressed capture is not lossless".into());
    }
    Ok(bytes)
}

fn fixed(
    body: &human_assembly::Assembly,
    lod: Lod,
    dest: &Path,
    audit: bool,
    controls: &ControlPoints,
    fields: Option<&SurfaceFields>,
) -> Result<()> {
    bake_with_fields(body, lod, dest, fields)?;
    let name = match lod {
        Lod::Full => "full",
        Lod::Viewport => "viewport",
    };
    let file = dest.join(format!("{name}.json"));
    let manifest = BakeManifest::verified(&fs::read_to_string(&file)?, lod)?;
    if audit {
        return Ok(());
    }
    let mut totals = (0, 0);
    let mut parents = [0usize; 25];
    let mut stats = PageStats::default();
    let mut skeleton = (0, 0, 0);
    let mut shaded = 0;
    let empty = ControlPoints::new();
    let scalp = manifest.scalp()?;
    for i in 0..manifest.count() {
        let path = dest.join(format!("{name}-{i:03}.bin"));
        let raw = fs::read(&path)?;
        if manifest.procedural() {
            for (vertices, _) in manifest.byte_ranges(i) {
                shaded += raw[vertices]
                    .as_chunks::<24>()
                    .0
                    .iter()
                    .filter(|row| (17..=32).contains(&row[19]))
                    .count();
            }
        }
        // Only T04, T05 and T08 include render-only modifiers.
        let points = if manifest.chunk_mask(i) & ((1 << 14) | (1 << 15) | (1 << 18)) != 0 {
            controls
        } else {
            &empty
        };
        // Skeleton groups 0 through 10, leg (23) and thorax (24).
        const RIGID: u32 = 0x7ff | (1 << 23) | (1 << 24);
        let rigid = manifest.chunk_mask(i) & RIGID != 0;
        let (encoded, part) = if let Some(field) = &scalp
            && !points.is_empty()
            && manifest.chunk_mask(i) == 1 << 14
        {
            human_capture_codec::encode_registered_pages(
                &raw,
                manifest.byte_ranges(i),
                points,
                &|p| field.map(p),
            )?
        } else {
            encode_pages(&raw, manifest.byte_ranges(i), points, rigid)?
        };
        let restored = match &scalp {
            Some(field) => {
                human_capture_codec::decode_with(&encoded, raw.len(), Some(&|p| field.map(p)))?
            }
            None => decode(&encoded, raw.len())?,
        };
        if restored != raw {
            return Err(format!("Geometry reconstruction failed for {name} page {i}").into());
        }
        let layer = manifest.chunk_mask(i).trailing_zeros() as usize;
        if rigid {
            skeleton.0 += part.position_bytes;
            skeleton.1 += part.adjacent_faces;
            skeleton.2 += encoded.len();
        }
        parents[layer] += part.parent_faces;
        stats.parent_faces += part.parent_faces;
        stats.vertices += part.vertices;
        stats.generated_vertices += part.generated_vertices;
        stats.controls += part.controls;
        stats.normal_bytes += part.normal_bytes;
        stats.bone_vertices += part.bone_vertices;
        stats.ramp_vertices += part.ramp_vertices;
        stats.optical_vertices += part.optical_vertices;
        stats.position_bytes += part.position_bytes;
        stats.index_bytes += part.index_bytes;
        stats.adjacency_pages += part.adjacency_pages;
        stats.adjacent_faces += part.adjacent_faces;
        stats.material_bytes += part.material_bytes;
        totals.0 += raw.len();
        totals.1 += encoded.len();
        fs::write(path, encoded)?;
    }
    // Catch silent regressions where falling back to full captures
    // produces identical pixels but discards the procedural representation.
    let ramps = if lod == Lod::Full {
        12_602_968
    } else {
        6_737_676
    };
    if manifest.procedural() {
        println!("{name} WebGPU tissue samples: {shaded}");
    }
    if stats.bone_vertices != 4_472_559
        || stats.ramp_vertices + shaded != ramps
        || (manifest.procedural() && shaded != ramps - 4_472_559)
        || stats.optical_vertices != 42_018
    {
        return Err(format!("Unexpected generated surface coverage: {stats:?}").into());
    }
    if lod == Lod::Full {
        for (layer, expected) in [(14, 1_995_332), (15, 26_847), (18, 273_398)] {
            if parents[layer] != expected {
                return Err(format!(
                    "Unexpected generated face count in layer {layer}: {}",
                    parents[layer]
                )
                .into());
            }
            println!("Layer {layer}: {expected} subdivided control faces");
        }
    }
    println!(
        "{name} rigid anatomy: {} position bytes, {} adjacent faces, {} total bytes",
        skeleton.0, skeleton.1, skeleton.2
    );
    println!(
        "{name} fixed anatomy: {} -> {} bytes, {stats:?}",
        totals.0, totals.1
    );
    Ok(())
}

// Each LOD has already passed its own decode and manifest checks. A
// viewport file can now refer to an identical full-detail file by its
// 12-byte basename. A valid compressed frame is at least 20 bytes.
fn share_fixed(dest: &Path) -> Result<()> {
    let count = |level: &str, lod: Lod| -> Result<usize> {
        let json = fs::read_to_string(dest.join(format!("{level}.json")))?;
        Ok(BakeManifest::verified(&json, lod)?.count())
    };
    let mut candidates = Vec::new();
    for i in 0..count("full", Lod::Full)? {
        let name = format!("full-{i:03}.bin");
        let len = fs::metadata(dest.join(&name))?.len();
        candidates.push((name, len));
    }
    let mut saved = 0;
    let mut shared = 0;
    for i in 0..count("viewport", Lod::Viewport)? {
        let path = dest.join(format!("viewport-{i:03}.bin"));
        let bytes = fs::read(&path)?;
        for (name, len) in &candidates {
            if *len == bytes.len() as u64 && bytes == fs::read(dest.join(name))? {
                fs::write(&path, name)?;
                shared += 1;
                saved += bytes.len() - name.len();
                break;
            }
        }
    }
    println!("{shared} shared files save {saved} bytes across both detail levels");
    Ok(())
}

enum BakeMode {
    Legacy,
    Reference(PathBuf),
    Procedural,
    Calibrated { path: PathBuf, fit_head: bool },
}

fn measurements(body: &human_assembly::Assembly, path: &Path) -> Result<SurfaceFields> {
    const SIZE: usize = 547_137;
    if fs::metadata(path)?.len() > (SIZE + human_capture_codec::OVERHEAD) as u64 {
        return Err("Oversized surface program".into());
    }
    let bytes = decode(&fs::read(path)?, SIZE)?;
    Ok(SurfaceFields::load(body, &bytes)?)
}

fn compress_edit(
    raw: &[u8],
    fields: Vec<(usize, usize, editable::RecipeField)>,
) -> Result<Vec<u8>> {
    use editable::RecipeField;
    let layout: Vec<_> = fields
        .into_iter()
        .map(|(offset, len, field)| Segment {
            offset,
            len,
            kind: match field {
                RecipeField::Correction => Kind::Correction,
                RecipeField::Triple => Kind::Position,
                RecipeField::Word => Kind::Index32,
            },
        })
        .collect();
    compressed(raw, &layout)
}

fn encode_edit(
    body: &human_assembly::Assembly,
    raw: &mut Vec<u8>,
    generated: bool,
) -> Result<Vec<u8>> {
    // Keep the verified source template for all 21 independent checks.
    let original = generated.then(|| raw.clone());
    if generated {
        editable::encode_bare(raw)?;
    } else {
        editable::encode_recipe(raw)?;
    }
    let encoded = compress_edit(raw, editable::recipe_layout(body))?;
    if let Some(original) = original {
        let bare = editable::decode_bare(raw)?;
        generated::verify_rest(&bare, body, raw, &original)?;
        *raw = original;
    } else {
        editable::restore(raw)?;
    }
    Ok(encoded)
}

fn bake(
    source: &mut Source,
    output: &Path,
    audit: bool,
    mode: BakeMode,
    generated: bool,
) -> Result<()> {
    let dest = output.join("bake");
    fs::create_dir(&dest)?;
    let manifest = String::from_utf8(read(source, "manifest.json", 4 << 20)?)?;
    let mut body = load_reader(&manifest, source.by_name("data.bin")?)?;
    let procedural = matches!(mode, BakeMode::Procedural | BakeMode::Calibrated { .. });
    let fit_head = matches!(mode, BakeMode::Calibrated { fit_head: true, .. });
    let mut raw = Vec::with_capacity(editable::SIZE);
    let signs = if source.comment() == materials::REVISION.as_bytes() {
        if !procedural {
            return Err("Sampled reference builds require the original archive".into());
        }
        Some(materials::restore(source, &body, &mut raw)?)
    } else {
        materials::reference(source, &mut body)?;
        editable::bake(&body, &mut raw)?;
        None
    };
    if audit {
        fs::write(dest.join("edit.bin"), &raw)?;
    } else {
        let encoded = encode_edit(&body, &mut raw, generated)?;
        println!("Editable anatomy: {} -> {} bytes", raw.len(), encoded.len());
        fs::write(dest.join("edit.bin"), &encoded)?;
    }
    let edit = editable::load(raw.as_slice())?;
    drop(raw);
    let mut presets = states::Presets::from_editable(edit)?;
    let mut pack = ZipWriter::new(File::create_new(output.join("model.hgp"))?);
    pack.set_comment(if generated {
        generated::REVISION
    } else {
        "HumanGenProc/1"
    });
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let beard = read(source, "beard/guides.bin", beard::SIZE)?;
    if beard.len() != beard::SIZE {
        return Err("Missing beard guides".into());
    }
    if !generated {
        pack.start_file("beard/guides.bin", options)?;
        if audit {
            pack.write_all(&beard)?;
        } else {
            pack.write_all(&compressed(&beard, &[])?)?;
        }
    }
    presets.stage("", &[], &beard)?;
    let mut recipe_bytes = 0;
    for percent in 13..=32 {
        let key = format!("fat/{percent}");
        let name = format!("{key}.bin");
        let bytes = read(source, &name, 32 << 20)?;
        pack.start_file(name, options)?;
        if audit {
            presets.stage(&key, &bytes, &beard)?;
            pack.write_all(&bytes)?;
        } else {
            let mut recipe = bytes;
            presets.encode_recipe(&key, &mut recipe)?;
            let (magic, payload) = if generated {
                (
                    states::SURFACE_RECIPE_MAGIC,
                    recipe
                        .get(..states::SURFACE_RECIPE_BYTES)
                        .ok_or("Truncated composition surfaces")?,
                )
            } else {
                (states::RECIPE_MAGIC, recipe.as_slice())
            };
            let layout = [Segment {
                offset: 0,
                len: payload.len(),
                kind: Kind::Correction,
            }];
            let encoded = compressed(payload, &layout)?;
            // Always run the full source reconstruction, including all guide
            // corrections and original attachment checks, before publishing.
            presets.stage_composition(&key, states::Composition::Generated(recipe), &beard)?;
            pack.write_all(magic)?;
            pack.write_all(&encoded)?;
            recipe_bytes += magic.len() + encoded.len();
        }
    }
    if !audit {
        println!("20 composition recipes: {recipe_bytes} bytes");
    }
    pack.finish()?;
    drop(presets);
    let program = || match signs.as_deref() {
        Some(s) => SurfaceFields::from_grain_signs(&body, s),
        None => SurfaceFields::procedural(&body),
    };
    let mut fields = match mode {
        BakeMode::Reference(path) => Some(measurements(&body, &path)?),
        BakeMode::Legacy => None,
        BakeMode::Procedural => Some(program()?),
        BakeMode::Calibrated { path, .. } => {
            let mut program = program()?;
            program.calibrate_normals(&body, &measurements(&body, &path)?)?;
            Some(program)
        }
    };
    if procedural {
        // Enforce the same shader-only path for both archive formats.
        body.skin_attributes = None;
        body.tissue_attributes = None;
    }
    if fit_head {
        fields
            .as_mut()
            .ok_or("Missing calibrated head fields")?
            .fit_head(&mut body)?;
    }
    fixed(
        &body,
        Lod::Viewport,
        &dest,
        audit,
        &ControlPoints::new(),
        fields.as_ref(),
    )?;
    // The render supplement keeps each source vertex in its original slot
    // and appends new edge and face points. Retain just the candidate cages
    // during the upgrade, before draw splitting introduces page-local IDs.
    let original: Vec<_> = body
        .meshes
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            !audit
                && matches!(
                    m.layer.split_whitespace().next(),
                    Some("T04" | "T05" | "T08")
                )
        })
        .map(|(i, m)| (i, m.vertices.clone()))
        .collect();
    let render = String::from_utf8(read(source, "quality_mesh/render.json", 4 << 20)?)?;
    quality::apply_reader(
        &mut body,
        &render,
        source.by_name("quality_mesh/render.bin")?,
        None,
    )?;
    if !procedural {
        body.render_tissue_attributes = Some(verified(
            source,
            "tissue/render.bin",
            38_444_223,
            "c8e8cfd7aac7175a003be6af0901d17e122223b62e8ef135990abc67a1748d3d",
        )?);
    }
    let mut controls = ControlPoints::new();
    for (id, points) in original {
        let mesh = &body.meshes[id];
        if mesh.normals.is_empty() {
            continue;
        }
        if mesh.vertices.len() < points.len() {
            return Err("Missing refined control vertices".into());
        }
        let registered = fields
            .as_ref()
            .map(|f| f.registered_surface(mesh))
            .transpose()?
            .flatten();
        let positions = registered.as_deref().unwrap_or(&mesh.vertices);
        for (xyz, source) in positions.iter().zip(points) {
            controls.entry(xyz.map(f32::to_bits)).or_insert(source);
        }
    }
    fixed(&body, Lod::Full, &dest, audit, &controls, fields.as_ref())?;
    if !audit {
        share_fixed(&dest)?;
        // Generated packs can be built without installing a web host.
        if generated {
            eyes::install(&dest)?;
        }
    }
    for name in ["full.json", "viewport.json"] {
        println!("{name} {:x}", Sha256::digest(fs::read(dest.join(name))?));
    }
    Ok(())
}

// These are the only files required beside the two private data stores.
// Copy the native server last to avoid exposing a half-built installation.
fn install_web(root: &Path, mode: WebMode) -> Result<()> {
    if !root.join("model.hgp").is_file() || !root.join("bake/edit.bin").is_file() {
        return Err("Build a compressed studio before refreshing its UI".into());
    }
    let server = format!("human-studio-server{}", std::env::consts::EXE_SUFFIX);
    let source = std::env::current_exe()?.with_file_name(&server);
    if !source.is_file() {
        return Err("Build human-studio-server alongside the baker first".into());
    }
    const FILES: [&str; 8] = [
        "LICENSE",
        "THIRD_PARTY_NOTICES.txt",
        "apps/web/index.html",
        "apps/web/assembly.css",
        "apps/web/export.css",
        "apps/web/assembly.js",
        "apps/web/pkg/human_host.js",
        "apps/web/pkg/human_host_bg.wasm",
    ];
    if !FILES.iter().all(|s| Path::new(s).is_file()) {
        return Err("Run from the repository root after building the web bindings".into());
    }
    generated::check_web(root, mode)?;
    eyes::install(&root.join("bake"))?;
    if mode == WebMode::SplitAdipose {
        split::install(root)?;
    }
    fs::create_dir_all(root.join("apps/web/pkg"))?;
    for name in FILES {
        fs::copy(name, root.join(name))?;
    }
    fs::write(
        root.join("README.txt"),
        "HumanGenProc private studio. Keep this directory together.\nRun human-studio-server and open the printed loopback URL in a WebGPU browser.\nThe code licence does not cover model.hgp or the baked anatomical data. Do not distribute these files.\n",
    )?;
    let target = root.join(&server);
    // Do not overwrite a running, unchanged executable during UI refresh.
    if !target.is_file() || fs::read(&source)? != fs::read(&target)? {
        fs::copy(source, target)?;
    }
    Ok(())
}

fn options(
    mut args: impl Iterator<Item = std::ffi::OsString>,
    usage: &'static str,
) -> Result<(bool, BakeMode, bool)> {
    let mut audit = false;
    let mut generated = false;
    let mut fit_head = false;
    let mut mode = None;
    while let Some(key) = args.next() {
        if key == "--raw" && !audit {
            audit = true;
        } else if key == "--generated" && !generated {
            generated = true;
        } else if key == "--fit-head" && !fit_head {
            fit_head = true;
        } else if mode.is_some() {
            return Err(usage.into());
        } else if key == "--legacy" {
            mode = Some(BakeMode::Legacy);
        } else if key == "--surface-fields" {
            mode = Some(BakeMode::Reference(args.next().ok_or(usage)?.into()));
        } else if key == "--calibrate-normals" {
            mode = Some(BakeMode::Calibrated {
                path: args.next().ok_or(usage)?.into(),
                fit_head: false,
            });
        } else {
            return Err(usage.into());
        }
    }
    if fit_head {
        let Some(BakeMode::Calibrated { fit_head, .. }) = &mut mode else {
            return Err("--fit-head requires --calibrate-normals FILE".into());
        };
        *fit_head = true;
    }
    if generated && (audit || !matches!(mode, Some(BakeMode::Calibrated { .. }))) {
        return Err("--generated requires --calibrate-normals FILE and compressed output".into());
    }
    Ok((audit, mode.unwrap_or(BakeMode::Procedural), generated))
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let usage = "Usage: human-studio-bake <original-model.hgp> <new-output-directory> [--raw] [--legacy | --surface-fields FILE | --calibrate-normals FILE [--fit-head]]\n       human-studio-bake <material-controls.hgp> <new-output-directory> --generated --calibrate-normals FILE [--fit-head]\n       human-studio-bake --web-only <output-directory> [--generated [--split-adipose]]\n       human-studio-bake --compile-fields <original-model.hgp> <measurements-dir> <new-file>\n       human-studio-bake --compile-materials <original-model.hgp> <new-controls.hgp>";
    let input = args.next().ok_or(usage)?;
    if input == "--compile-materials" {
        let original = args.next().ok_or(usage)?;
        let output = args.next().ok_or(usage)?;
        if args.next().is_some() {
            return Err(usage.into());
        }
        let mut source = ZipArchive::new(File::open(original)?)?;
        return materials::compile(&mut source, Path::new(&output));
    }
    if input == "--compile-fields" {
        let original = args.next().ok_or(usage)?;
        let measurements = args.next().ok_or(usage)?;
        let recipe = args.next().ok_or(usage)?;
        if args.next().is_some() {
            return Err(usage.into());
        }
        let mut source = ZipArchive::new(File::open(original)?)?;
        let manifest = String::from_utf8(read(&mut source, "manifest.json", 4 << 20)?)?;
        let body = load_reader(&manifest, source.by_name("data.bin")?)?;
        let bytes = SurfaceFields::compile(&body, Path::new(&measurements), |key| {
            read(&mut source, &format!("{key}.bin"), 32 << 20).map_err(|e| e.to_string())
        })?;
        let stream = compressed(&bytes, &[])?;
        println!(
            "Surface program {} -> {} bytes, {:x}",
            bytes.len(),
            stream.len(),
            Sha256::digest(&bytes)
        );
        SurfaceFields::load(&body, &bytes)?;
        File::create_new(recipe)?.write_all(&stream)?;
        return Ok(());
    }
    let output = args.next().ok_or(usage)?;
    if input == "--web-only" {
        return install_web(Path::new(&output), WebMode::parse(args, usage)?);
    }
    let (audit, mode, generated) = options(args, usage)?;
    let output = Path::new(&output);
    let mut source = ZipArchive::new(File::open(input)?)?;
    if source.comment() != b"HumanGenProc/1" && source.comment() != materials::REVISION.as_bytes() {
        return Err("Unknown source archive".into());
    }
    if generated && source.comment() != materials::REVISION.as_bytes() {
        return Err("--generated requires the material controls archive".into());
    }
    // Never overwrite an installed studio or modify the source pack.
    fs::create_dir(output)?;
    bake(&mut source, output, audit, mode, generated)?;
    if generated {
        println!(
            "Experimental data only. Install matching bindings with --web-only \"{}\" --generated",
            output.display()
        );
    } else if !audit {
        install_web(output, WebMode::Standard)?;
    }
    println!(
        "Verified 21 compositions. Private geometry written to {}",
        output.display()
    );
    Ok(())
}
