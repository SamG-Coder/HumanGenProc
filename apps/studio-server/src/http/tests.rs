use super::*;
use std::io::Cursor;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const INTENT: &str = "X-Assembly-Intent: accepted\r\nSec-Fetch-Site: same-origin\r\n";

fn request(path: &str, headers: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:8348\r\n{headers}\r\n")
}

fn archive(names: &[&str]) -> Cursor<Vec<u8>> {
    let mut pack = ZipWriter::new(Cursor::new(Vec::new()));
    pack.set_comment("HumanGenProc/1");
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for name in names {
        pack.start_file(*name, options).unwrap();
        pack.write_all(name.as_bytes()).unwrap();
    }
    pack.finish().unwrap()
}

#[test]
fn requires_exact_host_and_same_origin_private_intent() {
    for path in [
        "/local/fat/32.bin",
        "/local/bake/edit.bin",
        "/local/bake/eyes.bin",
        "/local/bake/walk.bin",
        "/local/bake/legs.bin",
        "/local/bake/legs-0-12.bin",
        "/local/bake/exterior.bin",
        "/local/bake/adipose.bin",
        "/local/bake/exterior-13.bin",
        "/local/bake/adipose-32.bin",
        "/local/manifest.json",
    ] {
        for headers in [
            "",
            "X-Assembly-Intent: accepted\r\n",
            "Sec-Fetch-Site: same-origin\r\n",
            "Sec-Fetch-Site: cross-site\r\nX-Assembly-Intent: accepted\r\n",
            &format!("{INTENT}Origin: http://localhost:8348\r\n"),
        ] {
            assert_eq!(
                parse(request(path, headers).as_bytes(), 8348),
                Err(FORBIDDEN)
            );
        }
        let accepted = request(path, &format!("{INTENT}Origin: http://127.0.0.1:8348\r\n"));
        assert!(parse(accepted.as_bytes(), 8348).unwrap().is_some());
    }
    let wrong_port = request("/", "");
    assert_eq!(parse(wrong_port.as_bytes(), 8347), Err(FORBIDDEN));
    let rebound = wrong_port.replace("127.0.0.1", "external.invalid");
    assert_eq!(parse(rebound.as_bytes(), 8348), Err(FORBIDDEN));
    let localhost = wrong_port.replace("127.0.0.1", "localhost");
    assert_eq!(
        parse(localhost.as_bytes(), 8348),
        Ok(Some(Route::Web("index.html")))
    );
}

#[test]
fn rejects_duplicate_headers_bodies_and_pipelining() {
    for extra in [
        "hOST: localhost:8348\r\n",
        "Sec-Fetch-Site: same-origin\r\n",
        "x-assembly-intent: accepted\r\n",
        "Content-Length: 1\r\n",
        "Transfer-Encoding: chunked\r\n",
    ] {
        let bytes = request("/local/data.bin", &format!("{INTENT}{extra}"));
        assert_eq!(parse(bytes.as_bytes(), 8348), Err(BAD_REQUEST));
    }
    assert_eq!(
        parse(request("/", "").repeat(2).as_bytes(), 8348),
        Err(BAD_REQUEST)
    );
    assert_eq!(
        parse(request("/", "").replace("GET", "POST").as_bytes(), 8348),
        Err(METHOD)
    );
    assert_eq!(parse(b"GET /index.html HTTP/1.1\r\n", 8348), Ok(None));
}

#[test]
fn only_editor_assets_are_routable() {
    for name in [
        "edit.bin",
        "eyes.bin",
        "walk.bin",
        "legs.bin",
        "legs-0-12.bin",
        "legs-3-32.bin",
        "fit-legs.bin",
        "fit-legs-0-12.bin",
        "exterior.bin",
        "adipose.bin",
        "full.json",
        "viewport.json",
        "full-000.bin",
        "viewport-999.bin",
    ] {
        let bytes = request(&format!("/local/bake/{name}?v=3"), INTENT);
        assert_eq!(parse(bytes.as_bytes(), 8348), Ok(Some(Route::Bake(name))));
    }
    for path in [
        "/model.hgp",
        "/pack.js",
        "/pkg/../model.hgp",
        "/local/%2e%2e/model.hgp",
        "/local/eyes/up.bin",
        "/local/eyes.bin",
        "/local/bake/eyes.bin:stream",
        "/local/bake/eyes/up.bin",
        "/walk.bin",
        "/local/walk.bin",
        "/local/bake/walk.bin:stream",
        "/local/bake/walk/1.bin",
        "/local/bake/walk-14.bin",
        "/local/bake/legs-4-21.bin",
        "/local/bake/fit-legs-4-21.bin",
        "/local/bake/legs-00-12.bin",
        "/local/bake/legs-0-012.bin",
        "/local/bake/legs-2-33.bin",
        "/local/bake/legs-0-11.bin",
        "/local/bake/legs-2-15.bin:stream",
        "/local/bake/adipose-013.bin",
        "/local/bake/exterior-13.bin:stream",
        "/local/bake/adipose/13.bin",
        "/local/bake/exterior-../fat/13.bin",
        "/local/adipose-13.bin",
        "/local/exterior.bin",
        "/local/motion/1.bin",
        "/local/render_states/motion/1.bin",
        "/local/fat/12.bin",
        "/local/fat/33.bin",
        "/local/fat/013.bin",
        "/local/bake/full-01.bin",
        "/local/bake/full-0000.bin",
        "/local/bake/full-+03.bin",
        "/local/bake/../model.hgp",
        "/local/bake/viewport-123.bin:stream",
    ] {
        assert_eq!(
            parse(request(path, INTENT).as_bytes(), 8348),
            Err(NOT_FOUND),
            "{path}"
        );
    }
    assert_eq!(content_type("human_host_bg.wasm"), "application/wasm");
    assert_eq!(content_type("walk.bin"), "application/octet-stream");
}

#[test]
fn split_recipes_match_exactly_the_twenty_compositions() {
    for kind in ["exterior", "adipose"] {
        for percent in 0..=99 {
            let name = format!("{kind}-{percent:02}.bin");
            let request = request(&format!("/local/bake/{name}"), INTENT);
            let expected = if (13..=32).contains(&percent) {
                Ok(Some(Route::Bake(name.as_str())))
            } else {
                Err(NOT_FOUND)
            };
            assert_eq!(parse(request.as_bytes(), 8348), expected);
        }
    }
}

#[test]
fn legacy_manifest_only_reports_editable_streams() {
    let mut model = Model::mount(archive(&[
        "data.bin",
        "manifest.json",
        "eyes/up.bin",
        "fat/13.bin",
        "fat/32.bin",
        "motion/1.bin",
        "render_states/motion/1.bin",
        "beard/guides.bin",
        "quality_mesh/render.json",
    ]))
    .unwrap();
    let mut out = Vec::new();
    respond(
        &mut out,
        Route::Model("manifest.json"),
        Path::new(""),
        &mut model,
    )
    .unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(text.contains("X-Assembly-States: fat/13,fat/32\r\n"));
    assert!(text.contains("X-Assembly-Extras: beard/guides.bin,quality_mesh/render.json\r\n"));
    assert!(text.contains("Cache-Control: no-store\r\n"));
    assert!(text.contains("Cross-Origin-Resource-Policy: same-origin\r\n"));
    assert!(text.contains("frame-ancestors 'none'"));
    assert!(text.ends_with("Content-Length: 13\r\n\r\nmanifest.json"));
}

#[test]
fn baked_pack_serves_presets_without_legacy_manifest() {
    let presets: Vec<_> = (13..=32).map(|p| format!("fat/{p}.bin")).collect();
    let mut names = vec!["beard/guides.bin"];
    names.extend(presets.iter().map(String::as_str));
    let mut model = Model::mount(archive(&names)).unwrap();
    let mut out = Vec::new();
    respond(
        &mut out,
        Route::Model("fat/32.bin"),
        Path::new(""),
        &mut model,
    )
    .unwrap();
    assert!(out.ends_with(b"\r\n\r\nfat/32.bin"));
    out.clear();
    respond(
        &mut out,
        Route::Model("manifest.json"),
        Path::new(""),
        &mut model,
    )
    .unwrap();
    assert!(out.starts_with(b"HTTP/1.1 404"));
    names.pop();
    assert!(Model::mount(archive(&names)).is_err());
}

#[test]
fn refuses_invalid_archive_metadata_and_hidden_duplicates() {
    let names = ["data.bin", "manifest.json", "fat/13.bin", "fat/14.bin"];
    let mut invalid = archive(&names);
    *invalid.get_mut().last_mut().unwrap() = b'2';
    assert!(Model::mount(invalid).is_err());
    assert!(Model::mount(archive(&["data.bin", "manifest.json", "../secret.bin"])).is_err());
    let mut duplicate = archive(&names);
    let bytes = duplicate.get_mut();
    for i in 0..bytes.len() - 10 {
        if &bytes[i..i + 10] == b"fat/14.bin" {
            bytes[i + 5] = b'3';
        }
    }
    assert!(Model::mount(duplicate).is_err());
}

#[test]
fn corrupt_payload_cannot_complete_a_download() {
    let mut source = archive(&["data.bin", "manifest.json"]);
    let offset = zip::ZipArchive::new(&mut source)
        .unwrap()
        .by_name("data.bin")
        .unwrap()
        .data_start() as usize;
    source.get_mut()[offset] ^= 1;
    let mut model = Model::mount(source).unwrap();
    let mut out = Vec::new();
    let error = respond(
        &mut out,
        Route::Model("data.bin"),
        Path::new(""),
        &mut model,
    )
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(out.ends_with(b"\r\n\r\n"));
}

#[test]
fn only_private_full_detail_page_names_can_be_shared() {
    assert_eq!(shared_name(b"full-000.bin"), Some("full-000.bin"));
    assert_eq!(shared_name(b"full-999.bin"), Some("full-999.bin"));
    for bytes in [
        b"full-../.bin",
        b"full-+00.bin",
        b"full-000.exe",
        b"../model.hgp",
        b"full-0:0.bin",
        b"full-0\x000.bin",
        &[255; 12],
    ] {
        assert!(shared_name(bytes).is_none());
    }
}
