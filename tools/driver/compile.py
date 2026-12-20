"""Compile the pinned Blender rig into data-only postfix instructions for Rust."""
import ast
import csv
import hashlib
import json
import math
import sys
from pathlib import Path

import bpy

ROOT = Path(__file__).resolve().parents[2]
FRAMES = (1, 35, 105, 210, 240, 255, 273, 310, 450)


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def compile_node(node, names):
    recurse = lambda item: compile_node(item, names)
    if isinstance(node, ast.Constant) and type(node.value) in (int, float) and math.isfinite(node.value):
        return [str(node.value)]
    if isinstance(node, ast.Name):
        return ["@" + str(names[node.id])]
    if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.USub):
        return recurse(node.operand) + ["neg"]
    if isinstance(node, ast.BinOp):
        op = {ast.Add: "+", ast.Sub: "-", ast.Mult: "*", ast.Div: "/"}[type(node.op)]
        return recurse(node.left) + recurse(node.right) + [op]
    if isinstance(node, ast.Call) and not node.keywords and isinstance(node.func, ast.Name):
        op = node.func.id
        if {"max": 2, "min": 2, "abs": 1, "sin": 1, "radians": 1}.get(op) == len(node.args):
            return [token for arg in node.args for token in recurse(arg)] + [op]
    raise ValueError("Unsupported driver syntax")


def extract(source, census, out):
    pin = json.loads((ROOT / "tools/rig/baseline.json").read_bytes())
    if digest(source) != pin["source"] or digest(census) != pin["census_sha256"]:
        raise ValueError("Unexpected source")
    data = json.loads(census.read_bytes())
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    scene = bpy.context.scene
    rig, = (obj for obj in scene.objects if obj.type == "ARMATURE")
    rig.data.pose_position = "POSE"
    with (ROOT / "research/reference/PSN511-motion/checks/controls.csv").open(encoding="utf8") as f:
        controls = list(csv.DictReader(f))
    ids = {}
    lines = []
    for row in controls:
        c = data["controls"][row["id"]]
        if any(float(row[k]) != c["limits"][k] and abs(float(row[k]) - c["limits"][k]) > 1e-5
               for k in ("min", "max", "default")):
            raise ValueError("Archived limits drift")
        if c["mismatch"] or c["path"] in ids:
            raise ValueError("Invalid control")
        ids[c["path"]] = len(lines)
        lines.append(f"C {row['id']} {row['units']} {row['min']} {row['max']}")
    keys = []
    metadata = []
    for fc, d in zip(rig.animation_data.drivers, data["drivers"], strict=True):
        if (fc.mute or fc.driver.type != "SCRIPTED" or d["expression"] != fc.driver.expression
                or fc.data_path != d["path"] or fc.array_index != d["index"]):
            raise ValueError("Driver mismatch")
        names = {name: ids[path] for name, owner, path in d["inputs"] if owner == rig.name}
        ops = compile_node(ast.parse(fc.driver.expression, mode="eval").body, names)
        if fc.keyframe_points:
            if (fc.extrapolation != "CONSTANT" or fc.modifiers or fc.data_path in ids
                    or any(p.interpolation != "LINEAR" for p in fc.keyframe_points)):
                raise ValueError("Unsupported curve")
            ids[fc.data_path] = len(lines)
        elif (fc.extrapolation != "LINEAR" or len(fc.modifiers) != 1
              or fc.modifiers[0].type != "GENERATOR" or tuple(fc.modifiers[0].coefficients) != (0., 1.)):
            raise ValueError("Unsupported generator")
        knots = [str(x) for p in fc.keyframe_points for x in p.co]
        kind = "aux" if knots else fc.data_path.split(".")[-1]
        if kind not in ("aux", "rotation_euler", "location"):
            raise ValueError("Unsupported pose target")
        lines.append(" ".join(["D", kind, *ops, "|", *knots]))
        keys.append((fc.data_path, fc.array_index))
        metadata.append(dict(slot=len(lines)-1, target=fc.data_path, index=fc.array_index, sources=names))
    if len(set(keys)) != 549:
        raise ValueError("Duplicate channels")
    for frame in FRAMES:
        scene.frame_set(frame)
        evaluated = rig.evaluated_get(bpy.context.evaluated_depsgraph_get())
        inputs = [evaluated.path_resolve(data["controls"][row["id"]]["path"]) for row in controls]
        targets = []
        for path, idx in keys:
            v = evaluated.path_resolve(path)
            targets.append(v if isinstance(v, (int, float)) else v[idx])
        lines.append(" ".join(["F", str(frame), *map(str, inputs + targets)]))
    if digest(source) != pin["source"]:
        raise ValueError("Original changed")
    out.mkdir(exist_ok=False, parents=True)
    (out / "targets.json").write_text(json.dumps(metadata, indent=2), encoding="utf8")
    (out / "program.txt").write_text("\n".join(lines) + "\n", encoding="utf8", newline="\n")
    print("Compiled", len(keys), "channels for frames", FRAMES)


if __name__ == "__main__":
    extract(*(Path(a).resolve() for a in sys.argv[1:]))
