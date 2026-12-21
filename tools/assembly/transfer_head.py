"""Transfer the existing Rust cranial registration once to the new Blender copy."""

from pathlib import Path
import sys
import json
import bl_animation
import bl_shape
import bpy
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from leg_depth import LOCAL, MANIFEST, archive, values, require, read_mesh, digest
from apply_thigh import assign


def run(source, output):
    require(output.suffix == ".blend" and not output.exists(), "Use a fresh output")
    manifest, binary = archive("assembly/manifest", MANIFEST)
    rows = manifest["meshes"]
    src = LOCAL / "head-transfer"
    require(
        digest(src / "points.bin") == "138decc445893682725d429b723b3e6c0a7959132e2a5417c17a10de661c1513",
        "Check changed head field before transfer",
    )
    points = np.fromfile(src / "points.bin", "<u4,<u4,3<f4")
    require(len(np.unique(points["f0"])) == 277, "Incomplete transfer")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    bl_animation.subdivision_budget()
    scene = bpy.context.scene
    require(
        "Head registration" not in scene and not bl_shape.command("shape", "preflight", {})["risks"],
        "Check scene",
    )
    skull = values(scene.objects["Cranium"].data.vertices, "co", 3)
    expected = {}
    peaks = {}
    for index in np.unique(points["f0"]):
        row = rows[index]
        obj = scene.objects[row["name"]]
        p = values(obj.data.vertices, "co", 3)
        original, _ = read_mesh(binary, row)
        subset = points[points["f0"] == index]
        ids, delta = subset["f1"], subset["f2"]
        local = ids
        if index == 1652:
            visible = ~values(obj.data.attributes["Privacy region"].data, "value", 1, bool)
            require(ids.min() >= 8 and ids.max() < len(original) - 84, "Unexpected skin index")
            local = np.flatnonzero(visible)[ids - 8]
        require(np.max(abs(original[ids] - p[local])) < 0.001 and obj.data.users == 1, obj.name)
        require(np.array_equal(np.array(obj.matrix_world), np.eye(4)), obj.name)
        if obj.data.shape_keys:
            for key in obj.data.shape_keys.key_blocks:
                k = values(key.data, "co", 3)
                k[local] += delta
                assign(key.data, k)
        p[local] += delta
        assign(obj.data.vertices, p)
        obj.data.update()
        expected[obj.name] = (local, p[local])
        peaks[obj.name] = float(np.linalg.norm(delta, axis=1).max())
    scene["Head registration"] = "HumanGenProc calibrated rest field, applied once"
    bpy.context.view_layer.update()
    bpy.ops.wm.save_as_mainfile(filepath=str(output), copy=True, relative_remap=True)
    bpy.ops.wm.open_mainfile(filepath=str(output), use_scripts=False)
    bl_animation.subdivision_budget()
    scene = bpy.context.scene
    require(
        np.array_equal(skull, values(scene.objects["Cranium"].data.vertices, "co", 3)), "Cranium changed"
    )
    for name, (ids, p) in expected.items():
        require(np.array_equal(p, values(scene.objects[name].data.vertices, "co", 3)[ids]), name)
    output.with_suffix(".json").write_text(
        json.dumps(
            dict(source=digest(source), output=digest(output), points=len(points), peak_mm=peaks),
            indent=2,
        )
    )
    print(len(expected), len(points), max(peaks.values()), peaks[rows[1652]["name"]])


if __name__ == "__main__":
    run(*(Path(x).resolve() for x in sys.argv[1:3]))
