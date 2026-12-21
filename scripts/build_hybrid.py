"""Build a new private HumanGenProc studio with the fitted model and generated host.

python scripts/build_hybrid.py .local/hybrid
python scripts/build_hybrid.py .local/hybrid --from-bake .local/column-lto
python scripts/build_hybrid.py .local/rebuilt --from-bake .local/hybrid --walk .local/hybrid/bake/walk.bin
python scripts/build_hybrid.py .local/combined --from-bake .local/hybrid --combined

The split studio loads exterior surfaces first and requests adipose and walk data on demand.
Keep the complete output private. Run human-studio-server from the new package.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
import zipfile
import zlib

from layer_crosswalk import ROOT, digest, require
from zero_download import SHELL, WASM, check_generated_tables, embedded_tables, inspect_file

LOCAL = ROOT / ".local"
EXE = ".exe" if os.name == "nt" else ""
BAKER = "human-studio-bake" + EXE
SERVER = "human-studio-server" + EXE
BINDGEN = "0.2.130"
WEB = Path("apps/web")
NOTICES = ("LICENSE", "THIRD_PARTY_NOTICES.txt")
STATIC = (*NOTICES, WEB / "index.html", WEB / "assembly.css", WEB / "export.css", WEB / "assembly.js")
# The Rust installer also accepts unfitted archives. This package requires both
# fitted hashes from crates/body-render/src/pages/bake.rs.
FITTED = {
    "full": "41db0384122479a99a953c2189e9d5a519401cc2e3ae09c83da128e4cac20daf",
    "viewport": "5ada6ff1596e025b2bb118857222012ee96d9f76b455545d592659e9294c56b9",
}
# The installer extracts the same visible T07 geometry for both detail levels.
EYE_GEOMETRY = "c8a33bd6aee734377a44b4b5860ccb4ddf66f139704764f214fa330dd7eb29b1"
EYE_BYTES = 71_718
EYE_STREAM = "fb54c6ab77c96bc83866cbc4edb1f1230f901056f1b07057a6204dc9a347b90a"
# The source walk is a separate private Blender capture, independent of
# the fitted bake and its compressed streams. It is served byte for byte.
WALK_BYTES = 13_473_725
WALK_STREAM = "9954e29aeb9234024285f4c69a0c48b3a9206bbd4bde91034bb687d3b8e75801"
FITTED_LEG_STREAM = "eedbc840e1a896e980a9951e6be0bcb277d527c7c474c2951167268b6f1741c0"
LEG_STREAM = "c1feb1c879ac18dfeaff30752e39eef1e258c74e43b91d40f64e71dee9c1f107"
# Decoded sizes for the rest template and each of the 20 composition recipes.
SPLIT_SIZES = {"exterior": (8_533_749, 1_695_132), "adipose": (3_206_624, 3_194_376)}
SPLIT_STREAMS = "fc5610666ea8ea78cbe5e98e8474f3dbff31c60990d48b716288d83dac5a2994"
# --web-only skips the native round trip of compressed data. Check the private
# inputs independently when reusing a bake. Both the original and registered
# subdivision encodings of the fitted model reproduce the same manifests.
MODEL = "dda0f51da303a1e30b2d5d77848020a0898d32ece61cc708dc712b97bea4ae01"
COMPRESSED = {
    "6116f5b52f0c346f5ab2f6f336ed448d59c7fb4e81481338a876d6d79d065cc1",
    "aa5c6b48fa83b51b9b6c67d3f07c0d91049d38c825f4072e862a27c4d94b04d3",
}


def compressed_signature(paths):
    """Hash the ordered basenames and their individual SHA-256 digests."""
    signature = hashlib.sha256()
    for path in sorted(paths):
        signature.update(path.name.encode() + b"\0" + bytes.fromhex(digest(path)))
    return signature.hexdigest()


def private_files(root, *, reused):
    """Only the manifest-listed pages, the editable template and model archive."""
    def checked(name):
        path = root / name
        require(path.is_file() and path.resolve() == path, f"Missing or linked private file {path}")
        return path

    model = checked("model.hgp")
    with zipfile.ZipFile(model) as pack:
        require(pack.comment == b"HumanGenProc/Generated1"
                and pack.namelist() == [f"fat/{n}.bin" for n in range(13, 33)]
                and all(i.compress_type == zipfile.ZIP_STORED for i in pack.infolist()),
                "Expected a generated model.hgp with 20 stored composition recipes")
    manifests = []
    binaries = [checked("bake/edit.bin")]
    for lod, expected in FITTED.items():
        path = checked(f"bake/{lod}.json")
        require(path.stat().st_size <= 512 * 1024, f"Oversized {lod} manifest")
        raw = path.read_bytes()
        require(hashlib.sha256(raw).hexdigest() == expected, f"Expected the fitted {lod} manifest")
        manifests.append(path)
        for index in range(len(json.loads(raw)["chunks"])):
            binaries.append(checked(f"bake/{lod}-{index:03}.bin"))
    if reused:
        require(digest(model) == MODEL, "Unrecognised generated composition archive")
        require(compressed_signature(binaries) in COMPRESSED,
                "Damaged or unknown compressed bake. Rebuild from controls.")
    return [model, *manifests, *binaries]


def copy_bake(source, package):
    files = private_files(source, reused=True)
    (package / "bake").mkdir(parents=True)
    for path in files:
        shutil.copyfile(path, package / path.relative_to(source))


def check_walk(path):
    require(path.is_file() and path.resolve() == path and path.stat().st_size == WALK_BYTES
            and digest(path) == WALK_STREAM, f"Missing or invalid source walk.bin at {path}")


def install_leg_depth(folder, target, html):
    """Publish the inspector only after copying the complete private set."""
    names = ["legs.bin"] + [f"legs-{v}-{p}.bin" for v in range(4) for p in range(12, 33)]
    # A rebake may read the two sets from a previously installed studio.
    fitted = folder if (folder / "fit-legs.bin").is_file() else folder.parent / "trialmaps"
    for src, prefix, pin in [(folder, "", LEG_STREAM), (fitted, "fit-", FITTED_LEG_STREAM)]:
        signature = hashlib.sha256()
        for name in sorted(names):
            path = src / (prefix + name if src == folder else name)
            require(path.is_file() and path.resolve() == path and 0 < path.stat().st_size <= 2**21,
                    f"Missing or invalid leg depth projection {path.name}")
            data = path.read_bytes()
            signature.update(data)
            (target / (prefix + name)).write_bytes(data)
        require(signature.hexdigest() == pin, "Changed leg depth capture")
    source = html.read_bytes()
    flag = b'id="legOverlay" hidden'
    require(source.count(flag) == 1, "Missing leg inspector entry")
    html.write_bytes(source.replace(flag, b'id="legOverlay"'))


def cargo(*args):
    # Use the paths Cargo actually built, including with CARGO_TARGET_DIR set.
    result = subprocess.run(["cargo", "build", "--locked", "--message-format=json-render-diagnostics", *args],
                            cwd=ROOT, check=True, stdout=subprocess.PIPE)
    return {Path(name).name: (Path(name), item["features"])
            for item in map(json.loads, result.stdout.splitlines()) if item["reason"] == "compiler-artifact"
            for name in item["filenames"]}


def build_tools(work, *, combined):
    version = subprocess.run(["wasm-bindgen", "--version"], cwd=ROOT, check=True,
                             stdout=subprocess.PIPE, text=True).stdout.strip()
    require(version == f"wasm-bindgen {BINDGEN}", f"Install wasm-bindgen-cli {BINDGEN} (found {version})")
    native = cargo("--release", "-p", "human-studio-bake", "-p", "human-studio-server")
    feature = "generated" if combined else "exterior"
    host = cargo("--profile", "web-procedural", "--target", "wasm32-unknown-unknown", "-p", "human-host",
                 "--lib", "--no-default-features", "--features", feature)
    require(BAKER in native and SERVER in native and "human_host.wasm" in host, "Missing Cargo artifacts")
    baker, server = native[BAKER][0], native[SERVER][0]
    wasm, features = host["human_host.wasm"]
    require(server == baker.with_name(SERVER), "The native server must be beside the baker")
    require(set(features) == {"generated", feature}, f"Unexpected human-host features {features}")
    # install_web reads its eight files relative to its working directory.
    # Stage a clean tree so default and experimental bindings stay untouched.
    (work / WEB / "pkg").mkdir(parents=True)
    for name in STATIC:
        shutil.copyfile(ROOT / name, work / name)
    subprocess.run(["wasm-bindgen", "--target", "web", "--remove-name-section", "--remove-producers-section",
                    "--out-dir", work / WEB / "pkg", wasm], cwd=ROOT, check=True)
    return baker


def check_edit_streams(package, *, combined):
    # The installer recreates these files from edit.bin and model.hgp. They
    # are deliberately excluded from the original private archive signature.
    expected = {}
    if not combined:
        for part, (rest, recipe) in SPLIT_SIZES.items():
            expected[f"{part}.bin"] = rest
            expected.update({f"{part}-{n}.bin": recipe for n in range(13, 33)})
    paths = [path for path in (package / "bake").iterdir() if path.name.startswith(tuple(SPLIT_SIZES))]
    changed = expected.keys() ^ {path.name for path in paths}
    require(not changed, f"Missing or unexpected edit streams {sorted(changed)}")
    for path in paths:
        require(path.is_file() and path.resolve() == path, f"Missing or linked edit stream {path}")
        size = expected[path.name]
        with path.open("rb") as stream:
            require(20 <= path.stat().st_size <= size + 20
                    and stream.read(12) == b"HGPCAP01" + size.to_bytes(4, "little"),
                    f"Incorrect capture format in {path.name}")
    if not combined:
        require(compressed_signature(paths) == SPLIT_STREAMS, "Damaged or unknown split edit streams")


def check_install(work, package, baker, *, combined):
    check_edit_streams(package, combined=combined)
    walk = package / "bake/walk.bin"
    if combined:
        require(not os.path.lexists(walk), "Unexpected walk.bin in a combined studio")
    else:
        check_walk(walk)
    # Older packages have no eye stream. Always use the newly installed one.
    eyes = package / "bake/eyes.bin"
    require(eyes.is_file() and eyes.resolve() == eyes and eyes.stat().st_size == EYE_BYTES
            and digest(eyes) == EYE_STREAM,
            "Missing or invalid bake/eyes.bin")
    server = package / SERVER
    require(os.access(server, os.X_OK) and digest(server) == digest(baker.with_name(SERVER)),
            "Server installation failed")
    for name in NOTICES:
        require(digest(package / name) == digest(work / name), f"Installed file differs from source {name}")
    shell = {}
    for route in SHELL:
        name = WEB / (route[1:] or "index.html")
        body = (package / name).read_bytes()
        require(body == (work / name).read_bytes(), f"Stale shell file {route}")
        inspect_file(route, body)
        shell[route] = body
    check_generated_tables({route: {"embeddedTables": embedded_tables(body)} for route, body in shell.items()})
    require(all(key in shell["/"] for key in (b'id="loading"', b'id="studio"', b'id="viewport"', b"./assembly.js"))
            and b"start_studio()" in shell["/assembly.js"], "Missing editor shell or studio entry point")
    js, wasm = shell["/pkg/human_host.js"], shell[WASM]
    for name in (b"start_studio", b"generated_studio", b"exterior_studio"):
        expected = name != b"exterior_studio" or not combined
        js_export = b"export function " + name + b"(" in js
        wasm_export = bytes([len(name)]) + name + b"\0" in wasm
        require(js_export == wasm_export == expected, f"Incorrect studio export {name.decode()}")
    require(all(pin.encode() in wasm for pin in FITTED.values()), "Host lacks fitted model hashes")
    require(EYE_GEOMETRY.encode() in wasm, "Host lacks the fitted eye geometry hash")


def require_new(output):
    require(not os.path.lexists(output), f"Choose a new output directory. Already exists {output}")


def mandible_weights(walk):
    """Extract Mandible from HGW1 before compression so lip controls work even without Walk."""
    check_walk(walk)
    data = walk.read_bytes()
    header = struct.unpack_from("<16I", data)
    require(data[:4] == b"HGW1" and header[1] == 134709, "Unexpected recording layout")
    rows = struct.unpack_from("<134710I", data, header[5]*4)
    ids, weights = header[6]*4, header[7]*4
    result = bytearray(134709)
    for i, (start, end) in enumerate(zip(rows, rows[1:])):
        j = data.find(b"\x27", ids+start, ids+end)  # Mandible, palette index 39
        if j >= 0:
            result[i] = round(255 * struct.unpack_from("<f", data, weights+(j-ids)*4)[0])
    require(max(result) == 205, "Mandible membership does not match the recording")
    return result


def build(output, *, from_bake=None, controls=None, fields=None, walk=None, leg_depth=None, combined=False, detail_pack=None):
    require_new(output)
    output = output.resolve()
    if from_bake is not None:
        require(controls is None and fields is None, "--from-bake cannot be combined with --controls or --fields")
        from_bake = from_bake.resolve(strict=True)
        require(not output.is_relative_to(from_bake), "Keep the new package outside the source bake")
    else:
        controls = (controls or LOCAL / "material-controls.hgp").resolve(strict=True)
        if fields is None:
            fields = LOCAL / "reference.hgf"
            if not fields.exists() and (LOCAL / "surf-calibrated.hgf").is_file():
                fields = LOCAL / "surf-calibrated.hgf"
        fields = fields.resolve(strict=True)
        with zipfile.ZipFile(controls) as pack:
            require(pack.comment == b"HumanGenProc/MaterialControls1", "Expected a material controls archive")
        with fields.open("rb") as stream:
            require(stream.read(12) == b"HGPCAP01" + (547_137).to_bytes(4, "little"),
                    "Expected the calibrated surface fields")
    require(not combined or detail_pack is None, "--detail-pack needs a split studio")
    require(not combined or walk is None, "--walk cannot be combined with --combined")
    require(not combined or leg_depth is None, "--leg-depth needs a split studio")
    if not combined:
        walk = Path(os.path.abspath(walk or LOCAL / "skeleton-original/walk-muscles.bin"))
        check_walk(walk)
        if leg_depth is None:
            candidates = ([from_bake / "bake"] if from_bake else []) + [LOCAL / "leg-audit/maps"]
            leg_depth = next((folder for folder in candidates if (folder / "legs.bin").is_file()), None)
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".hybrid-", dir=output.parent) as scratch:
        work = Path(scratch)
        package = work / "studio"
        if from_bake is not None:
            copy_bake(from_bake, package)
        baker = build_tools(work, combined=combined)
        if from_bake is None:
            subprocess.run([baker, controls, package, "--generated", "--calibrate-normals", fields, "--fit-head"],
                           cwd=work, check=True)
        if leg_depth is not None:
            install_leg_depth(leg_depth.resolve(strict=True), package / "bake", work / WEB / "index.html")
        portraits = LOCAL / "portraits.webp"
        if portraits.is_file():
            inspect_file("/portraits.webp", portraits.read_bytes())
            html = work / WEB / "index.html"
            html.write_bytes(html.read_bytes().replace(b'<main id="studio"', b'<main data-portraits id="studio"')
                             .replace(b"</head>", b'<link rel="preload" as="image" href="./portraits.webp"></head>'))
        if detail_pack is not None:
            require(16 <= detail_pack.stat().st_size <= 8 << 20, "Invalid skin detail size")
            raw = detail_pack.read_bytes()
            require(raw.startswith(b"HGD1"), "Invalid skin detail pack")
            stream = zlib.compress(raw + mandible_weights(walk), level=9)
            pin = hashlib.sha256(stream).hexdigest().encode()
            html = work / WEB / "index.html"
            page = html.read_bytes()
            require(page.count(b'id="viewport"') == 1, "Expected one viewport")
            html.write_bytes(page.replace(b'id="viewport"', b'data-skin-detail="' + pin + b'" id="viewport"'))
        install = [baker, "--web-only", package, "--generated"]
        if not combined:
            install.append("--split-adipose")
        subprocess.run(install, cwd=work, check=True)
        if detail_pack is not None:
            (package / "bake/detail.bin").write_bytes(stream)
        if not combined:
            shutil.copyfile(walk, package / "bake/walk.bin")
        if portraits.is_file():
            shutil.copyfile(portraits, package / WEB / "portraits.webp")
        private_files(package, reused=from_bake is not None)
        check_install(work, package, baker, combined=combined)
        if os.name == "posix":
            package.chmod(0o700)
        require_new(output)
        package.rename(output)
    return output / SERVER


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("output", type=Path, help="New private package directory")
    parser.add_argument("--from-bake", type=Path, help="Reuse a fitted generated studio's private files")
    parser.add_argument("--combined", action="store_true", help="Load exterior and adipose data together")
    parser.add_argument("--walk", type=Path, help="Private Blender walk (default .local/skeleton-original/walk-muscles.bin)")
    parser.add_argument("--leg-depth", type=Path, help="Private leg depth fields (auto-detected in a split bake)")
    parser.add_argument("--detail-pack", type=Path, help="Private uncompressed HGD1 skin corrections")
    parser.add_argument("--controls", type=Path, help="Material archive (default .local/material-controls.hgp)")
    parser.add_argument("--fields", type=Path, help="Calibrated .local/reference.hgf or .local/surf-calibrated.hgf")
    args = parser.parse_args()
    try:
        server = build(**vars(args))
    except (OSError, ValueError, zipfile.BadZipFile, subprocess.CalledProcessError) as error:
        parser.error(str(error))
    print(f"Built private HumanGenProc studio. Run {server}")


if __name__ == "__main__":
    main()
