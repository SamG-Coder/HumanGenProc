"""BlenderCLI extraction of preserved-volume limb groups at both draw resolutions."""

from pathlib import Path
import sys

import bl_animation
import bpy
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from leg_depth import LOCAL, MANIFEST, archive, require, values, digest


def run(source, work):
    manifest, _ = archive("assembly/manifest", MANIFEST)
    require(
        digest(source) == manifest["source_sha256"] and work.is_relative_to(LOCAL.resolve()),
        "Check source and work folder",
    )
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    bl_animation.subdivision_budget()
    scene = bpy.context.scene
    names = list(np.load(work / "skin.npz")["names"])
    objects = []
    for row in manifest["meshes"]:
        if not row["layer"].startswith(("T04 ", "T03 ")):
            continue
        obj = scene.objects[row["name"]]
        if (
            min(v[2] for v in obj.bound_box) > 900
            or max(v[2] for v in obj.bound_box) < 500
            or max(abs(v[0]) for v in obj.bound_box) >= 185
        ):
            continue
        if not any(g.name.startswith("Femur -") for g in obj.vertex_groups):
            continue
        require(
            any(m.type == "ARMATURE" and m.use_deform_preserve_volume for m in obj.modifiers), obj.name
        )
        objects.append(obj)
    require(len(objects) == 140, "Unexpected femoral muscle inventory")
    for lod in ["viewport", "full"]:
        if lod == "full":
            for o in objects:
                for m in o.modifiers:
                    if m.type == "SUBSURF":
                        m.levels = m.render_levels
                        m.show_viewport = True
        graph = bpy.context.evaluated_depsgraph_get()
        points, rows = [], []
        for o in objects:
            mesh = o.evaluated_get(graph).data
            points.append(values(mesh.vertices, "co", 3))
            groups = np.array([names.index(g.name) for g in o.vertex_groups])
            table = np.zeros((len(mesh.vertices), len(groups)), np.float32)
            for v in mesh.vertices:
                for g in v.groups:
                    table[v.index, g.group] = g.weight
            require(np.allclose(table.sum(axis=1), 1, atol=0.0001), o.name)
            ids = np.argsort(-table, axis=1, kind="stable")[:, :12]
            w = np.take_along_axis(table, ids, axis=1)
            require(w.sum(1).min() > 0.995, o.name)
            packed = np.zeros((len(w), 12, 2), np.uint8)
            packed[:, : ids.shape[1], 0] = groups[ids]
            packed[:, : ids.shape[1], 1] = np.diff(
                np.rint(np.cumsum(w / w.sum(1, keepdims=True), axis=1) * 255), axis=1, prepend=0
            )
            require(np.all(packed[:, :, 1].sum(1) == 255), o.name)
            packed[packed[:, :, 1] == 0] = 0
            rows.append(packed)
        data = np.vstack(rows)
        np.savez(work / f"muscle-{lod}.npz", xyz=np.vstack(points), rows=data)
        print(lod, len(objects), len(data), len(np.unique(data.reshape(-1, 24).view("V24"))), flush=True)


if __name__ == "__main__":
    run(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
