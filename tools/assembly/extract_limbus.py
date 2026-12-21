"""Capture the T12 opacity field in the frozen assembly's vertex order.

    & $env:BLENDERCLI_EXE tools/assembly/extract_limbus.py "$env:STUDY_DIR/Groom.blend"
    python tools/assembly/extract_limbus.py --verify

The source shader mixes its surface with transparency. Its saved point
attribute is a transparency weight, evaluated before fitting the shell.
"""

import argparse
import hashlib
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
LOCAL = HERE.parents[1] / ".local"
OUTPUT = LOCAL / "fields-audit/limbus.bin"
SHA256 = "fc6f3fac317d61159caa1d96d9f6c71e8ff266b1a53a6a20245bee6d01958b39"
NAMES = ("Bulbar conjunctiva estimate.l", "Bulbar conjunctiva estimate.r")
RINGS, POINTS = 49, 256


def verify(payload):
    if len(payload) != len(NAMES) * RINGS * POINTS or hashlib.sha256(payload).hexdigest() != SHA256:
        raise ValueError("T12 opacity differs from the approved vertex table")


def extract(source):
    import bpy
    import numpy as np

    sys.path.insert(0, str(HERE))
    from check_pack import verify as verify_pack
    from export import digest, require, values, world

    assembly = LOCAL / "assembly"
    verify_pack(assembly)
    manifest = json.loads((assembly / "manifest.json").read_bytes())
    pin = manifest["source_sha256"]
    require(digest(source) == pin, "Unrecognised Groom.blend")
    entries = [m for m in manifest["meshes"] if m["layer"].startswith("T12 ")]
    require(tuple(m["name"] for m in entries) == NAMES, "Unexpected T12 manifest order")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    scene = bpy.context.scene
    scene.frame_set(manifest["frame"])
    graph = bpy.context.evaluated_depsgraph_get()
    payload = bytearray()
    with (assembly / "data.bin").open("rb") as stream:
        for entry in entries:
            name = entry["name"]
            obj = scene.objects[name].evaluated_get(graph)
            mesh = obj.data
            require(len(mesh.vertices) == entry["vertices"] == RINGS * POINTS, name)
            require([mat.name for mat in mesh.materials] == entry["materials"], name)
            # Check both point order and triangle winding against the original
            # pack. Later GPU page assembly remaps points into first-use order.
            stream.seek(entry["offset"])
            xyz = world(values(mesh.vertices, "co", 3), np.array(obj.matrix_world, dtype="<f4"))
            mesh.calc_loop_triangles()
            triangles = values(mesh.loop_triangles, "vertices", 3, "<i4")
            require(len(triangles) == entry["triangles"], name)
            for field in (xyz, triangles):
                require(stream.read(field.nbytes) == field.tobytes(), f"Geometry differs on {name}")
            attr = mesh.attributes["Limbal transition"]
            require(attr.domain == "POINT" and attr.data_type == "FLOAT", name)
            opacity = 1.0 - values(attr.data, "value").astype(np.float64)
            require(len(opacity) == len(xyz) and ((0 <= opacity) & (opacity <= 1)).all(), name)
            payload.extend(np.floor(opacity * 255 + 0.5).astype("u1").tobytes())
    require(digest(source) == pin, "Source changed during capture")
    verify(payload)
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    if not OUTPUT.exists():
        with OUTPUT.open("xb") as file:
            file.write(payload)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("source", nargs="?", type=Path, help="Groom.blend from the frozen assembly")
    mode.add_argument("--verify", action="store_true", help="Verify the local table without Blender")
    args = parser.parse_args()
    if args.source:
        extract(args.source.resolve())
    verify(OUTPUT.read_bytes())
    print(OUTPUT.name, OUTPUT.stat().st_size, SHA256)
