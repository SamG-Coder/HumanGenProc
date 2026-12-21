//! Opt-in transport for the generated groom. Keep the reference bake and
//! the checks against every original capture independent of this format.
use super::Result;
use human_assembly::{Assembly, editable};
use std::{fs, path::Path};

pub(super) const REVISION: &str = "HumanGenProc/Generated1";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum WebMode {
    Standard,
    Generated,
    SplitAdipose,
}

impl WebMode {
    pub(super) fn parse(
        args: impl Iterator<Item = std::ffi::OsString>,
        usage: &'static str,
    ) -> Result<Self> {
        let mut generated = false;
        let mut split = false;
        for flag in args {
            if flag == "--generated" && !generated {
                generated = true;
            } else if flag == "--split-adipose" && !split {
                split = true;
            } else {
                return Err(usage.into());
            }
        }
        match (generated, split) {
            (false, false) => Ok(Self::Standard),
            (true, false) => Ok(Self::Generated),
            (true, true) => Ok(Self::SplitAdipose),
            (false, true) => Err("--split-adipose requires --web-only DIR --generated".into()),
        }
    }
}

pub(super) fn verify_rest(
    bare: &Assembly,
    source: &Assembly,
    restored: &[u8],
    original: &[u8],
) -> Result<()> {
    if !editable::is_sparse(bare)
        || !bare.hair.is_empty()
        || bare.meshes.len() != source.meshes.len()
    {
        return Err("Invalid generated editable inventory".into());
    }
    // The sparse body retains its complete header, mesh arrays and two
    // material fields. Derive the omitted range from verified dimensions.
    let skin = bare
        .skin_attributes
        .as_deref()
        .ok_or("Missing skin fields")?;
    let tissue = bare
        .tissue_attributes
        .as_deref()
        .ok_or("Missing tissue fields")?;
    let guides: usize = source
        .hair
        .iter()
        .map(|bank| {
            // XYZ positions, radii, triangle indices and barycentric weights.
            bank.positions.len() * 16 + bank.anchors.len() * 24
        })
        .sum();
    let end = original.len() - skin.len() - tissue.len();
    let start = end - guides;
    if restored[..start] != original[..start]
        || restored[start..end].iter().any(|&v| v != 0)
        || restored[end..] != original[end..]
        || skin.as_slice() != &original[end..end + skin.len()]
        || tissue != &original[end + skin.len()..]
    {
        return Err("Generated template changed a retained field or kept guide data".into());
    }
    Ok(())
}

// wasm-bindgen emits the function name in both the JS facade and the WASM
// export table (length-prefixed UTF-8 name followed by function kind 0).
fn compatible(js: &str, wasm: &[u8], mode: WebMode) -> bool {
    let exported = |marker: &[u8]| wasm.windows(marker.len()).any(|w| w == marker);
    let split = mode == WebMode::SplitAdipose;
    wasm.starts_with(b"\0asm")
        && (mode == WebMode::Standard
            || (js.contains("export function generated_studio(")
                && exported(b"\x10generated_studio\x00")))
        && js.contains("export function exterior_studio(") == split
        && exported(b"\x0fexterior_studio\x00") == split
}

pub(super) fn check_web(root: &Path, mode: WebMode) -> Result<()> {
    let pack = zip::ZipArchive::new(fs::File::open(root.join("model.hgp"))?)?;
    if (mode != WebMode::Standard) != (pack.comment() == REVISION.as_bytes()) {
        return Err("Use --web-only DIR --generated only for a generated studio".into());
    }
    if !compatible(
        &fs::read_to_string("apps/web/pkg/human_host.js")?,
        &fs::read("apps/web/pkg/human_host_bg.wasm")?,
        mode,
    ) {
        return Err(match mode {
            WebMode::SplitAdipose => {
                "Rebuild human-host with --features exterior for --split-adipose"
            }
            WebMode::Generated => {
                "Install generated bindings, or use --split-adipose with exterior bindings"
            }
            WebMode::Standard => "Install standard bindings for the original studio",
        }
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BakeMode, options};

    #[test]
    fn generated_requires_calibration_and_compression() {
        let parse = |args: &[&str]| options(args.iter().map(Into::into), "usage");
        for args in [
            &["--generated"][..],
            &["--generated", "--legacy"],
            &["--generated", "--surface-fields", "input"],
            &["--raw", "--calibrate-normals", "input", "--generated"],
            &["--generated", "--generated", "--calibrate-normals", "input"],
            &["--generated", "--calibrate-normals"],
            &[
                "--generated",
                "--calibrate-normals",
                "input",
                "--split-adipose",
            ],
        ] {
            assert!(parse(args).is_err());
        }
        for args in [
            ["--generated", "--calibrate-normals", "input"],
            ["--calibrate-normals", "input", "--generated"],
        ] {
            assert!(matches!(
                parse(&args),
                Ok((
                    false,
                    BakeMode::Calibrated {
                        fit_head: false,
                        ..
                    },
                    true
                ))
            ));
        }
        assert!(matches!(
            parse(&[]),
            Ok((false, BakeMode::Procedural, false))
        ));
        assert!(matches!(
            parse(&["--raw", "--legacy"]),
            Ok((true, BakeMode::Legacy, false))
        ));
        assert!(matches!(
            parse(&["--calibrate-normals", "input"]),
            Ok((
                false,
                BakeMode::Calibrated {
                    fit_head: false,
                    ..
                },
                false
            ))
        ));
    }

    #[test]
    fn head_fit_only_changes_calibrated_geometry() {
        let parse = |args: &[&str]| options(args.iter().map(Into::into), "usage");
        for args in [
            &["--fit-head"][..],
            &["--fit-head", "--legacy"],
            &["--surface-fields", "input", "--fit-head"],
            &["--fit-head", "--calibrate-normals", "input", "--fit-head"],
        ] {
            assert!(parse(args).is_err());
        }
        assert!(matches!(
            parse(&["--fit-head", "--calibrate-normals", "input"]),
            Ok((false, BakeMode::Calibrated { fit_head: true, .. }, false))
        ));
        assert!(matches!(
            parse(&["--generated", "--calibrate-normals", "input", "--fit-head"]),
            Ok((false, BakeMode::Calibrated { fit_head: true, .. }, true))
        ));
    }

    #[test]
    #[ignore = "requires the private material controls archive"]
    fn generated_edit_retains_surfaces_and_drops_guides() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let mut source = zip::ZipArchive::new(fs::File::open(root.join("material-controls.hgp"))?)?;
        let manifest = String::from_utf8(crate::read(&mut source, "manifest.json", 4 << 20)?)?;
        let body = human_assembly::load_reader(&manifest, source.by_name("data.bin")?)?;
        let mut raw = Vec::with_capacity(editable::SIZE);
        crate::materials::restore(&mut source, &body, &mut raw)?;
        let encoded = crate::encode_edit(&body, &mut raw, true)?;
        assert_eq!(editable::load(raw.as_slice())?.hair.len(), 22);
        let mut restored = human_capture_codec::decode(&encoded, editable::SIZE)?;
        let bare = editable::decode_bare(&mut restored)?;
        verify_rest(&bare, &body, &restored, &raw)?;
        eprintln!("Generated editable body {} bytes", encoded.len());
        Ok(())
    }

    #[test]
    fn split_install_requires_generated_web_mode() {
        let parse = |flags: &[&str]| WebMode::parse(flags.iter().map(Into::into), "usage");
        assert_eq!(parse(&[]).unwrap(), WebMode::Standard);
        assert_eq!(parse(&["--generated"]).unwrap(), WebMode::Generated);
        for flags in [
            ["--generated", "--split-adipose"],
            ["--split-adipose", "--generated"],
        ] {
            assert_eq!(parse(&flags).unwrap(), WebMode::SplitAdipose);
        }
        for flags in [
            &["--split-adipose"][..],
            &["--generated", "--generated"],
            &["--generated", "--split-adipose", "--split-adipose"],
            &["--generated", "--raw"],
        ] {
            assert!(parse(flags).is_err());
        }
    }

    #[test]
    fn reject_missing_or_stale_binding() {
        let js = "export function generated_studio() { return wasm.generated_studio(); }";
        let wasm = b"\0asm\x10generated_studio\x00";
        assert!(compatible(js, wasm, WebMode::Generated));
        assert!(!compatible("", wasm, WebMode::Generated));
        assert!(!compatible(js, b"\0asm", WebMode::Generated));
        assert!(!compatible(
            js,
            b"\0asm\x10generated_studio\x01",
            WebMode::Generated
        ));
        let split_js = format!("{js}\nexport function exterior_studio() {{}}");
        let split_wasm = b"\0asm\x10generated_studio\x00\x0fexterior_studio\x00";
        assert!(compatible(&split_js, split_wasm, WebMode::SplitAdipose));
        assert!(!compatible(&split_js, wasm, WebMode::SplitAdipose));
        assert!(!compatible(js, split_wasm, WebMode::SplitAdipose));
        assert!(!compatible(&split_js, split_wasm, WebMode::Generated));
        assert!(!compatible(&split_js, split_wasm, WebMode::Standard));
    }
}
