"""Re-evaluate the pinned anatomy and shaders without replacing local captures.

This is an offline workstation check. Each Blender invocation uses an unchanged
source script in a temporary tree. Only byte counts and digests are printed.
"""
import argparse
import hashlib
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LOCAL = ROOT / ".local"
PROGRAMS = (
    "tools/reference/freeze.py",
    "tools/reference/baseline.json",
    "tools/assembly/export.py",
    "tools/quality_mesh/export_render.py",
    "tools/skin/extract.py",
    "tools/tissue_material/extract.py",
    "research/anatomy.csv",
    "research/hair.csv",
)
CAPTURES = (
    "assembly/manifest.json", "assembly/data.bin",
    "quality_mesh/render.json", "quality_mesh/render.bin",
    "skin/attributes.bin", "skin/oracle.bin", "skin/alternate.bin",
    "tissue/attributes.bin", "tissue/render.bin",
)


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as stream:
        while block := stream.read(1 << 20):
            result.update(block)
    return result.hexdigest()


def compare(actual, expected, name):
    sha = digest(actual)
    if sha != expected:
        raise ValueError(f"Different source bytes in {name} ({sha})")
    print(f"{name} {actual.stat().st_size:,} bytes {sha}", flush=True)


def verify(blender, study):
    scene = study / "Groom.blend"
    pin = json.loads((ROOT / "tools/reference/baseline.json").read_bytes())
    compare(scene, pin["inputs"]["Groom.blend"], "Groom.blend")
    for path in CAPTURES:
        if not (LOCAL / path).is_file():
            raise FileNotFoundError(f"Prepare the verified study files first, missing {path}")
    with tempfile.TemporaryDirectory(prefix="check-blender-", dir=LOCAL) as folder:
        root = Path(folder)
        for name in PROGRAMS:
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, root / name)
        private = root / ".local"
        mapping = private / "freeze" / "mapping.json"

        def run(program, *args):
            print(f"Running {program}", flush=True)
            proc = subprocess.run([blender, root / "tools" / program, *args],
                                  cwd=root, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            if proc.returncode:
                message = proc.stdout.decode(errors="replace")[-1800:]
                raise RuntimeError(f"BlenderCLI failed on {program}\n{message}")

        run("reference/freeze.py", study, mapping.parent)
        compare(mapping, pin["mapping_sha256"], "Evaluated scene mapping")
        run("assembly/export.py", scene, mapping)
        run("quality_mesh/export_render.py", scene)
        run("skin/extract.py", scene)
        run("tissue_material/extract.py", scene, "attributes")
        run("tissue_material/extract.py", scene, "render")
        for name in CAPTURES:
            compare(private / name, digest(LOCAL / name), name)
    compare(scene, pin["inputs"]["Groom.blend"], "Groom.blend after verification")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--blender", type=Path, required=True, help="Trusted BlenderCLI executable")
    parser.add_argument("--study", type=Path, required=True, help="Original directory containing Groom.blend")
    options = parser.parse_args()
    verify(options.blender.resolve(strict=True), options.study.resolve(strict=True))
