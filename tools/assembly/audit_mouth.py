"""Audit the pinned Blender jaw drivers and export sparse rest attachments.

Run from the repository root with a new private folder
    blender.exe tools/assembly/audit_mouth.py Groom.blend .local/mouth-source/verified

Only unsaved in-memory pose controls are changed. Keep the private output out
of source control. These are animation checks on one reconstructed adult.
"""

import json
from pathlib import Path
import sys

import bl_animation
import bpy
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from check_pack import ROOT, verify
from extract_normals import check_geometry, digest, require

LOCAL = ROOT / ".local"
CASES = [
    (0, 0, 0), (7, 0, 0), (15, 0, 0), (27.4, 0, 0),
    (0, 1, 0), (0, 0, 1), (0, 0, -1), (7, .3, .35),
    (13, .8, -.2), (0, .41, .33), (27.4, 1, 1),
    (1, .77, .23), (10, 1, 1), (16, 1, .5),
]


def attachments(scene, manifest):
    result = {}
    dg = bpy.context.evaluated_depsgraph_get()
    with (LOCAL / "assembly/data.bin").open("rb") as data:
        for layer, index in (("T09", 1652), ("T02", 57)):
            entry = manifest["meshes"][index]
            obj = scene.objects[entry["name"]].evaluated_get(dg)
            data.seek(entry["offset"])
            check_geometry(data, obj.data, np.array(obj.matrix_world, dtype="<f4"), entry)
            jaw = obj.vertex_groups["Mandible"].index
            weight = np.zeros(len(obj.data.vertices), dtype="<f4")
            for vertex in obj.data.vertices:
                for g in vertex.groups:
                    if g.group == jaw:
                        weight[vertex.index] = g.weight
            require(np.isfinite(weight).all() and 0 <= weight.min() < weight.max() <= 1, layer)
            ids = np.flatnonzero(weight > 0).astype("<u4")
            result[layer] = dict(ids=ids, weights=weight[ids])
    return result


def driver(opening, forward, left):
    """Reproduce motion/axial.py in Blender axes, before engine conversion."""
    pro = np.interp(forward, [0, .1, .2, .3, .4, .55, 1], [0, .85, 2.2, 3.1, 3.57, 3.58, 3.02])
    side = np.interp(abs(left), [0, .05, .1, .2, .4, .6, .8, 1], [0, .73, 2.05, 3.9, 5.1, 5.6, 6.4, 7.5])
    gain = np.interp(opening, [0, 4, 10, 18, 27.4], [1, .72, .24, .03, 0])
    a = opening + max(pro, side) * (1 - opening / 27.4)
    b, c = forward * gain, left * gain
    euler = np.deg2rad([a - .6 * b + .5 * abs(c), -1.3 * c, 2.7 * c])
    dx = [.94 * c, -10.62 * a / 27.4 - 2.62 * b - 2.03 * abs(c),
          -10.19 * a / 27.4 - 4.86 * b - 2.68 * abs(c)]
    sx, sy, sz = np.sin(euler)
    cx, cy, cz = np.cos(euler)
    rx = np.array([[1, 0, 0], [0, cx, -sx], [0, sx, cx]])
    ry = np.array([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]])
    rz = np.array([[cz, -sz, 0], [sz, cz, 0], [0, 0, 1]])
    return rz @ ry @ rx, dx


def pose_matrix(bone):
    return np.array(bone.matrix) @ np.linalg.inv(np.array(bone.bone.matrix_local))


def check_scene(source):
    verify(LOCAL / "assembly")
    pin = json.loads((HERE.parent / "reference/baseline.json").read_bytes())
    manifest = json.loads((LOCAL / "assembly/manifest.json").read_bytes())
    require(digest(source) == manifest["source_sha256"] == pin["inputs"]["Groom.blend"], "Wrong scene")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    bl_animation.subdivision_budget()
    scene = bpy.context.scene
    scene.frame_set(pin["frame"])
    rig = next(obj for obj in scene.objects if obj.type == "ARMATURE")
    require(rig.data.pose_position == "REST" and rig["Body fat percent"] == 12., "Unexpected pose")
    bindings = attachments(scene, manifest)
    centre = np.array(rig.data.bones["M | Temporomandibular"].head_local)
    # Suppress the saved action for the isolated control sweep. Retain the
    # authored drivers and divide out the measured parent skull transform.
    rig.data.pose_position = "POSE"
    rig.animation_data.action = None
    channel = rig.pose.bones["Control  |  Jaw"]
    samples = []
    for opening, forward, left in CASES:
        channel["Open"] = float(opening)
        channel["Protrude"] = float(forward)
        channel["Left glide"] = float(left)
        rig.update_tag()
        scene.frame_set(pin["frame"])
        bones = rig.evaluated_get(bpy.context.evaluated_depsgraph_get()).pose.bones
        m = np.linalg.solve(pose_matrix(bones["Cranium"]), pose_matrix(bones["Mandible"]))
        rotation, movement = driver(opening, forward, left)
        travel = m[:3, :3] @ centre + m[:3, 3] - centre
        dr = float(np.linalg.norm(rotation - m[:3, :3]))
        dt = float(np.linalg.norm(movement - travel))
        require(dr < 1e-6 and dt < .001, f"Jaw transfer drift at {opening}, {forward}, {left}")
        samples.append(dict(openDeg=opening, protrusion=forward, glide=left,
                            rotationFrobeniusError=dr, travelErrorMm=dt))
    require(digest(source) == manifest["source_sha256"], "Scene file changed")
    return bindings, dict(source=manifest["source_sha256"], frame=pin["frame"],
                          nonzeroWeights={k: len(v["ids"]) for k, v in bindings.items()},
                          samples=samples)


if __name__ == "__main__":
    output = Path(sys.argv[2]).resolve()
    require(output.is_relative_to(LOCAL.resolve()) and not output.exists(), "Use a new .local directory")
    weights, report = check_scene(Path(sys.argv[1]).resolve())
    output.mkdir(parents=True)
    for name, sparse in weights.items():
        np.savez(output / f"{name}-mandible.npz", **sparse)
    (output / "audit.json").write_text(json.dumps(report, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    print("Verified", len(report["samples"]), "jaw controls and T09/T02 weight order", output)
