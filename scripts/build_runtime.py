"""Compile a private, standalone Studio from verified model streams and the web build.

Run python scripts/build_runtime.py, then copy .local/runtime as a unit.
Inside that directory run python scripts/serve.py --runtime.
The asset is a lossless stored ZIP64 archive. It contains private model data.
Do not publish the output. Blender and the original source tree are unnecessary
on the target. All work is streamed, including the final read-back.
"""
import argparse
import filecmp
import hashlib
import json
from pathlib import Path
import shutil
import tempfile
import zipfile

from serve import ROOT, TYPES, WEB, server

DESTINATION = ROOT / ".local/runtime"
CHUNK = 1024 * 1024
# SHA-256 of sorted member names and their SHA-256 hashes. Update only
# alongside reviewed changes to the assembly, materials or state captures.
MODEL = "bb40d82bdd948056bafb114e37d2f15ccbc91d36d52fedcd82c27f27276fbe2a"


def inputs():
    with server(0, True) as study:
        paths = {key.removeprefix("/local/"): path for key, path in study.assets.items()
                 if not key.startswith("/local/presets/")}
    return paths


def compile_model(paths, target):
    hashes = {}
    with zipfile.ZipFile(target, "x") as archive:
        archive.comment = b"HumanGenProc/1"
        for name, path in sorted(paths.items()):
            digest = hashlib.sha256()
            with path.open("rb") as source, archive.open(name, "w") as output:
                while block := source.read(CHUNK):
                    digest.update(block)
                    output.write(block)
            hashes[name] = digest.hexdigest()
    fingerprint = hashlib.sha256(json.dumps(hashes, sort_keys=True).encode()).hexdigest()
    if fingerprint != MODEL:
        raise ValueError(f"Missing or changed model streams ({fingerprint})")
    with zipfile.ZipFile(target) as archive, server(0, False, archive) as runtime:
        if len(runtime.assets) != len(paths):
            raise ValueError("Incorrect model stream count")
        for name, expected in hashes.items():
            digest = hashlib.sha256()
            with archive.open(runtime.assets["/local/" + name]) as stream:
                while block := stream.read(CHUNK):
                    digest.update(block)
            if digest.hexdigest() != expected:
                raise ValueError(f"Read-back mismatch for {name}")
    print(f"Verified {len(paths)} model streams, {target.stat().st_size:,} bytes")


def build(web_only):
    DESTINATION.mkdir(parents=True, exist_ok=True)
    if web_only and not (DESTINATION / "model.hgp").is_file():
        raise ValueError("Build the model first")
    with tempfile.TemporaryDirectory(dir=DESTINATION.parent) as folder:
        staging = Path(folder)
        (staging / "README.txt").write_text(
            "HumanGenProc private runtime. Keep the entire directory together.\n"
            "Run python scripts/serve.py --runtime with Python 3.10+ and open the printed address.\n"
            "The code license does not grant rights to redistribute model.hgp.\n",
            encoding="utf-8",
        )
        files = {"scripts/serve.py": ROOT / "scripts/serve.py", "LICENSE": ROOT / "LICENSE"}
        files.update({"apps/web" + key: WEB / key[1:] for key in TYPES})
        for name, path in files.items():
            target = staging / name
            target.parent.mkdir(exist_ok=True, parents=True)
            shutil.copyfile(path, target)
        if not web_only:
            archive = staging / "model.hgp"
            compile_model(inputs(), archive)
            installed = DESTINATION / "model.hgp"
            # A running Windows server holds its archive open. Avoid rewriting
            # an identical file, and fail before updating the UI on conflicts.
            if not installed.is_file() or not filecmp.cmp(archive, installed, shallow=False):
                archive.replace(installed)
        for path in staging.rglob("*"):
            if path.is_file() and path.name != "model.hgp":
                dest = DESTINATION / path.relative_to(staging)
                dest.parent.mkdir(exist_ok=True, parents=True)
                path.replace(dest)
    print(f"Private runtime ready at {DESTINATION}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--web-only", action="store_true", help="Refresh app and server only")
    build(parser.parse_args().web_only)
