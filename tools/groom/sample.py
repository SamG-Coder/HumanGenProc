"""Extract pinned guide attributes and evaluated snapshots. No scene writes."""
import json
import struct
import sys
from pathlib import Path

import bl_animation
import bpy
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "reference"))
from freeze import SKIN, digest, read_csv, values


def check(ok, what):
    if not ok:
        raise ValueError(what)


def controls(obj, keys, changes=None):
    mod = obj.modifiers["Regional hair controls"]
    check(mod.node_group.name == "Groom | Live skin attachment", obj.name)
    if changes:
        for name, value in changes.items():
            mod.properties.inputs[keys[name]]["value"] = value
        obj.update_tag()
    return [mod.properties.inputs[keys[key]]["value"] for key in
            ("Amount %", "Coarse hairs %", "Length", "Diameter")]


def candidates(path, rows, objects):
    with path.open("wb") as output:
        for row, obj in zip(rows, objects, strict=True):
            h = obj.data
            n, k = int(row["pool"]), int(row["points"])
            check(n == len(h.curves) and k * n == len(h.points), obj.name)
            check(np.all(np.diff(values(h.curve_offset_data, "value", dtype="<i4")) == k), obj.name)
            attr = h.attributes
            output.write(struct.pack("<II", n, k))
            for i in range(3):
                values(attr[f"Anchor {i}"].data, "value", dtype="<i4").tofile(output)
            values(attr["Barycentric"].data, "vector", 3).tofile(output)
            for key in ["Rank", "Maturity"]:
                values(attr[key].data, "value").tofile(output)
            values(attr["Local strand"].data, "vector", 3).tofile(output)
            values(h.points, "radius").tofile(output)


def snapshot(path, scene, rows, objects, keys):
    bpy.context.view_layer.update()
    dg = bpy.context.evaluated_depsgraph_get()
    skin = scene.objects[SKIN].evaluated_get(dg)
    with path.open("wb") as output:
        v = values(skin.data.vertices, "co", 3)
        output.write(struct.pack("<I", len(v)))
        v.tofile(output)
        for row, obj in zip(rows, objects, strict=True):
            ev = obj.evaluated_get(dg)
            h = ev.data
            check(ev.matrix_world == skin.matrix_world, obj.name)
            check(len(h.points) == len(h.curves) * int(row["points"]), obj.name)
            output.write(struct.pack("<4fI", *controls(obj, keys), len(h.curves)))
            if h.points:
                values(h.points, "position", 3).tofile(output)
                values(h.points, "radius").tofile(output)


def main(source, dest):
    pin = json.loads((HERE.parent / "reference/baseline.json").read_bytes())
    expected = pin["inputs"]["Groom.blend"]
    check(digest(source) == expected, "Unexpected model")
    dest.mkdir(exist_ok=False, parents=True)
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    print(bl_animation.subdivision_budget(), flush=True)
    scene = bpy.context.scene
    scene.frame_set(240)
    rows = read_csv("hair.csv")
    objects = [scene.objects["Hair | " + r["region"]] for r in rows]
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    keys = json.loads(scene["Groom inputs"])
    check(len(objects) == 22 and rig.data.pose_position == "REST", "Unexpected baseline")
    for row, obj in zip(rows, objects, strict=True):
        settings = controls(obj, keys)
        expected_settings = [float(row["amount_pct"]), float(row["coarse_pct"]), 1, 1]
        check(np.allclose(settings, expected_settings, atol=1e-5, rtol=0), row["region"])
        bsdf = next(n for n in obj.data.materials[0].node_tree.nodes if n.type == "BSDF_HAIR_PRINCIPLED")
        check(abs(bsdf.inputs["Melanin"].default_value - float(row["melanin"])) < 1e-5, obj.name)
    candidates(dest / "guides.bin", rows, objects)
    snapshot(dest / "rest.bin", scene, rows, objects, keys)
    rig.data.pose_position = "POSE"
    scene.frame_set(18)
    snapshot(dest / "walk.bin", scene, rows, objects, keys)
    rig.data.pose_position = "REST"
    scene.frame_set(240)
    rig["Body fat percent"] = 32.0
    rig.update_tag()
    for obj in objects:
        controls(obj, keys, {"Amount %": 100., "Coarse hairs %": 47., "Length": 1.4, "Diameter": 1.7})
    snapshot(dest / "dense.bin", scene, rows, objects, keys)
    for obj in objects:
        controls(obj, keys, {"Amount %": 0.})
    snapshot(dest / "off.bin", scene, rows, objects, keys)
    check(digest(source) == expected, "Source changed")
    print("Groom evaluation complete", flush=True)


if __name__ == "__main__":
    main(*(Path(arg).resolve() for arg in sys.argv[1:]))
