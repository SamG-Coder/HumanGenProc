"""Validate a closed, hash-pinned static Studio. No Blender installation needed."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import stat
import struct
import subprocess
import sys
import zipfile

from layer_crosswalk import ROOT, digest, require
from zero_download import SHELL, WASM, inspect_file

sys.path.insert(0, str(ROOT / "tools/rig"))
from rest_verify import check_pack

# Keys are indices in the two immutable manifests, not filesystem globs.
# Omit layer numbers 15, 17, 18. Hands, feet and thorax are generated.
# Only the viewport muscle pages differ from their full-detail equivalents.
FULL = (*range(5), *range(8, 30), 31, 36, 37, 38)
VIEWPORT = (16, 17, 18)
LAYERS = {"full": FULL, "viewport": VIEWPORT}
UNPUBLISHED = {15, 17, 18}
PROCEDURAL = {4, 5, 24}
BAKE = frozenset({
    "eyes.bin", "detail.bin", "full.json", "viewport.json",
    *(f"{p}{s}.bin" for p in ("exterior", "adipose")
      for s in ["", *(f"-{i}" for i in range(13, 33))]),
    *(f"{lod}-{i:03}.bin" for lod, ids in LAYERS.items() for i in ids),
})
FILES = frozenset({
    *(route[1:] or "index.html" for route in SHELL),
    "portraits.webp", "NOTICES.txt", "assets/rest.hgrz", "assets/rig.glb",
    *("assets/bake/" + name for name in BAKE),
})
# SHA-256 over UTF-8 basenames (NUL terminated) and binary SHA-256 values,
# in filename order. Changing the reviewed model requires a new source review.
BAKE_SHA = "7258de0594c2b436c1f3f9ceda1d6110f8e590c26749e16cf4f1841bd24b6ce1"
GLB_SHA = "8a31a55ebe050c7b0b96cfbd283fdbe6259cf0f4eb4bfb8c96304ea3bb622016"
ARCHIVE = "HumanGenProc-web-alpha.zip"
MAX_SIZE = 160 * 1024 * 1024


def check_glb(path):
    require(digest(path) == GLB_SHA, "Unrecognised rig")
    raw = path.read_bytes()
    magic, version, size, n, kind = struct.unpack_from("<4sIII4s", raw)
    require((magic, version, size, kind) == (b"glTF", 2, len(raw), b"JSON"), "Invalid GLB")
    gltf = json.loads(raw[20:20+n])
    require("animations" not in gltf and not gltf.get("images") and
            len(gltf["skins"]) == 1 and len(gltf["skins"][0]["joints"]) == 532 and
            len(gltf["meshes"]) == 1 and all(p["mode"] == 1 for p in gltf["meshes"][0]["primitives"]),
            "Expected rest joints and line guides only")


def check_names(names):
    require(len(names) == len(set(names)), "Duplicate entry in site")
    require(set(names) == FILES, f"Unexpected or missing files {sorted(set(names) ^ FILES)}")


def check_layers(bake):
    signature = sha256()
    for name in sorted(BAKE):
        signature.update(name.encode() + b"\0" + bytes.fromhex(digest(bake / name)))
    require(signature.hexdigest() == BAKE_SHA, "Static input differs from reviewed model")
    for level, ids in LAYERS.items():
        data = json.loads((bake / (level + ".json")).read_bytes())
        inventory = data["inventory"]["layers"]
        require(len(inventory) == 25 and data["version"] == 3 and data["lod"] == level,
                "Unknown static layout")
        require([inventory[i]["name"][:3] for i in sorted(UNPUBLISHED)] == ["T05", "T07", "T08"],
                "Unexpected layer order")
        for i in ids:
            pages = data["chunks"][i]["pages"]
            require(pages and all(p["layer"] not in UNPUBLISHED | PROCEDURAL for p in pages),
                    "Disallowed anatomy page")


def check_site(site):
    site = site.resolve(strict=True)
    paths = list(site.rglob("*"))
    for p in paths:
        require(not p.is_symlink() and p.resolve(strict=True) == p and (p.is_file() or p.is_dir()),
                "No links or special entries allowed")
    files = [p for p in paths if p.is_file()]
    check_names([p.relative_to(site).as_posix() for p in files])
    size = sum(p.stat().st_size for p in files)
    require(size <= MAX_SIZE, "Static site size exceeds limit")
    for route in (*SHELL, "/portraits.webp"):
        inspect_file(route, (site / (route[1:] or "index.html")).read_bytes())
    html = (site / "index.html").read_text(encoding="utf8")
    for text in ("./NOTICES.txt", "./assets/rig.glb", "./assets/rest.hgrz", 'id="jawOpen"',
                 'id="studio"', 'data-portraits', 'id="retryStudio"', "./assembly.js"):
        require(text in html, f"Missing public control {text}")
    for text in ("motionWalk", "motionScrub", "motionPlay", "jawCycle", "legOverlay", "legDialog"):
        require(text not in html, f"Unexpected local control {text}")
    notices = (site / "NOTICES.txt").read_text(encoding="utf8")
    require(all(text in notices for text in ("BodyParts3D", "Z-Anatomy", "CC BY-SA 4.0",
            "Cessford", "MIT License", "Rust WebAssembly runtime dependencies", "NumPy")),
            "Missing credit or software notice")
    host = (site / WASM[1:]).read_bytes()
    require(b"./assets/" in host and all(s not in host for s in (
            b"./local/", b"bake/walk.bin", b"HGW1", b"bake/fit-legs")),
            "Expected the static public WASM host")
    bake = site / "assets/bake"
    check_layers(bake)
    require(f'data-skin-detail="{digest(bake / "detail.bin")}"' in html, "Skin hash mismatch")
    check_glb(site / "assets/rig.glb")
    rig = check_pack(site / "assets/rest.hgrz")
    print(f"Checked {len(files)} files, {size:,} bytes, {rig['bones']} bones, "
          f"{rig['influences']:,} influences")
    return size


def read_pin(path):
    pin = json.loads(path.read_bytes())
    require(set(pin) == {"tag", "source", "sha256", "bytes"}, "Invalid release fields")
    require(re.fullmatch(r"v\d+\.\d+\.\d+-alpha\.\d+", pin["tag"]), "Unexpected release tag")
    require(re.fullmatch(r"[0-9a-f]{40}", pin["source"]) and
            re.fullmatch(r"[0-9a-f]{64}", pin["sha256"]), "Invalid release digest")
    require(type(pin["bytes"]) is int and 0 < pin["bytes"] <= MAX_SIZE, "Invalid archive size")
    return pin


def unpack(archive, pin, destination):
    require(archive.stat().st_size == pin["bytes"] and digest(archive) == pin["sha256"],
            "Wrong release asset")
    with zipfile.ZipFile(archive) as bundle:
        entries = bundle.infolist()
        check_names([i.filename for i in entries])
        require(not bundle.comment and sum(i.file_size for i in entries) <= MAX_SIZE, "Invalid archive")
        for i in entries:
            require(i.filename == i.orig_filename and stat.S_ISREG(i.external_attr >> 16)
                    and not i.extra and not i.comment and i.flag_bits == 0 and
                    i.compress_type in (zipfile.ZIP_DEFLATED, zipfile.ZIP_STORED), "Invalid entry")
        destination.mkdir(parents=True, exist_ok=False)
        for name in sorted(FILES):
            path = destination / name
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("xb") as out:
                out.write(bundle.read(name))
    check_site(destination)


def package(site, release_dir, tag, source):
    check_site(site)
    release_dir.mkdir(parents=True, exist_ok=False)
    archive = release_dir / ARCHIVE
    with zipfile.ZipFile(archive, "x") as bundle:
        for name in sorted(FILES):
            entry = zipfile.ZipInfo(name)
            entry.create_system = 3
            entry.external_attr = (stat.S_IFREG | 0o644) << 16
            method = zipfile.ZIP_STORED if name.endswith((".bin", ".webp", ".hgrz")) else zipfile.ZIP_DEFLATED
            bundle.writestr(entry, (site / name).read_bytes(), compress_type=method)
    record = {"tag": tag, "source": source, "sha256": digest(archive), "bytes": archive.stat().st_size}
    pin = release_dir / "alpha.json"
    pin.write_bytes((json.dumps(record, indent=2) + "\n").encode())
    unpack(archive, read_pin(pin), release_dir / "verified")
    print(archive, record)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    cmds = parser.add_subparsers(dest="cmd", required=True)
    cmds.add_parser("check").add_argument("site", type=Path)
    pack = cmds.add_parser("package")
    pack.add_argument("site", type=Path)
    pack.add_argument("release_dir", type=Path)
    pack.add_argument("tag")
    deploy = cmds.add_parser("stage")
    deploy.add_argument("pin", type=Path)
    deploy.add_argument("destination", type=Path)
    deploy.add_argument("--archive", type=Path)
    args = parser.parse_args()
    if args.cmd == "check":
        check_site(args.site)
    elif args.cmd == "package":
        require(args.release_dir.resolve().is_relative_to((ROOT / ".local").resolve()),
                "Build the archive below .local")
        require(not subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT),
                "Commit the source before packaging")
        source = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
        package(args.site, args.release_dir, args.tag, source)
    else:
        pin = read_pin(args.pin)
        archive = args.archive
        if archive is None:
            archive = args.destination.parent / ARCHIVE
            subprocess.run(["gh", "release", "download", pin["tag"], "--repo", "SamG-Coder/HumanGenProc",
                            "--pattern", ARCHIVE, "--output", archive], check=True)
        unpack(archive, pin, args.destination)


if __name__ == "__main__":
    main()
