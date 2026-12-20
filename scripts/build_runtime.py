"""Collect the 44 verified source streams for the native Rust baker.

Only required once on the original workstation. The intermediate private
model.hgp is a stored ZIP64 archive. The portable studio uses a separately
baked and compressed archive in .local/studio. Neither may be published.
"""
import argparse
import filecmp
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import zipfile

from serve import ROOT, server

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


def archive_sources():
    DESTINATION.mkdir(parents=True, exist_ok=True)
    installed = DESTINATION / "model.hgp"
    with tempfile.TemporaryDirectory(dir=DESTINATION.parent) as folder:
        archive = Path(folder) / "model.hgp"
        compile_model(inputs(), archive)
        if installed.is_file():
            if not filecmp.cmp(archive, installed, shallow=False):
                raise ValueError("Existing source archive differs. Keep a separate copy before rebuilding.")
        else:
            archive.replace(installed)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--archive-only", action="store_true", help="Prepare the original private archive only")
    mode.add_argument("--web-only", action="store_true", help="Refresh a compiled .local/studio app")
    args = parser.parse_args()
    if not args.web_only:
        archive_sources()
    if not args.archive_only:
        # Convenience wrapper for the original extraction workflow. The
        # installed directory has no Python dependencies.
        subprocess.run(["cargo", "build", "--release", "--locked", "-p", "human-studio-server"], cwd=ROOT, check=True)
        output = ROOT / ".local/studio"
        refresh = args.web_only or (output / "model.hgp").is_file()
        action = "--web-only" if refresh else str(DESTINATION / "model.hgp")
        subprocess.run(["cargo", "run", "--release", "--locked", "-p", "human-studio-bake", "--",
                        action, str(output)], cwd=ROOT, check=True)
