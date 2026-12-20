"""Inspect the actual frame-240 skin graph and sample it on the walking timeline."""
import sys
from pathlib import Path
import bpy
import bl_animation
import numpy as np

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/reference"))
from freeze import digest, values, SKIN

source = Path(sys.argv[1]).resolve()
out = ROOT / ".local/resistance"
out.mkdir(parents=True, exist_ok=True)
expected = "1fb2fa41a069888b3f5f429379d7bd1f6a44af9ea51fe9ce07330ed692ed4730"
if digest(source) != expected:
    raise ValueError("Unexpected source")
bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
print(bl_animation.subdivision_budget())
scene = bpy.context.scene
skin = scene.objects[SKIN]
rig = next(x for x in scene.objects if x.type == "ARMATURE")
modifier = skin.modifiers["03  |  Skin tension and compression"]
tree = modifier.node_group
print(rig.data.pose_position, rig["Skin resistance"], rig["Body fat percent"])
for n in tree.nodes:
    print(n.type, getattr(n, "operation", ""), getattr(n, "domain", ""),
          [(i.name, i.default_value) for i in n.inputs if not i.is_linked and hasattr(i, "default_value") and i.enabled])
print([(x.driver.expression, x.driver.is_valid) for x in tree.animation_data.drivers])


# A disposable evaluation probe stops at the output of the skin graph.
# Never render, save or change the original coverage modifier.
probe = skin.copy()
probe.hide_render = True
scene.collection.objects.link(probe)
if probe.modifiers[-1].name != "Privacy blur":
    raise ValueError("Unexpected stack")
probe.modifiers.remove(probe.modifiers[-1])


def snapshot(frame, amount):
    rig["Skin resistance"] = amount
    rig.update_tag()
    bpy.context.view_layer.update()
    ev = probe.evaluated_get(bpy.context.evaluated_depsgraph_get())
    mesh = ev.data
    pos = values(mesh.vertices, "co", 3)
    ref = values(mesh.attributes["Dermal reference"].data, "vector", 3)
    loops = values(mesh.loops, "vertex_index", dtype="<i4")
    starts = values(mesh.polygons, "loop_start", dtype="<i4")
    counts = np.diff(np.append(starts, len(loops))).astype("<u4")
    print(frame, amount, rig["Skin resistance"], len(pos), len(loops), np.max(abs(pos-ref)), flush=True)
    return pos, ref, loops, counts


for mode, frame, fat in (("REST", 240, 12), ("POSE", 53, 12), ("POSE", 159, 12),
                         ("POSE", 53, 18), ("POSE", 159, 32)):
    rig.data.pose_position = mode
    scene.frame_set(frame)
    rig["Body fat percent"] = float(fat)
    raw, rest, ids, sizes = snapshot(frame, 0.0)
    if rig["Body fat percent"] != fat:
        raise ValueError("Unexpected body fat setting")
    temp = out / f"{frame}-{fat}.tmp"
    with temp.open("wb") as f:
        np.array([len(raw), len(ids), len(sizes)], dtype="<u4").tofile(f)
        for arr in (raw, rest, ids, sizes):
            arr.tofile(f)
        for amount in (0.68, 1.0):
            actual, ref, ids2, sizes2 = snapshot(frame, amount)
            if not all(np.array_equal(a, b) for a, b in [(rest,ref),(ids,ids2),(sizes,sizes2)]):
                raise ValueError("A rest or topology input changed")
            print("response mm", np.max(abs(actual-raw)), flush=True)
            response = np.linalg.norm(actual - raw, axis=1).max()
            if mode == "POSE" and (not np.isfinite(response) or response < 0.1):
                raise ValueError("Resistance driver did not act on the walking pose")
            actual.tofile(f)
    temp.replace(out / f"{frame}-{fat}.bin")
if digest(source) != expected:
    raise ValueError("Source changed")
