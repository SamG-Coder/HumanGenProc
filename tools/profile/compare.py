"""Independent geometry comparison against the evaluated Blender source."""
import hashlib
import json
import sys
from pathlib import Path

import bpy
import numpy as np


def section_depth(points, faces, height):
    """Full projected anterior-posterior span at one horizontal section."""
    tri = points[faces]
    start = tri.reshape(-1, 3)
    end = np.roll(tri, -1, axis=1).reshape(-1, 3)
    cross = (start[:, 2] <= height) != (end[:, 2] <= height)
    if not cross.any():
        return None
    origin = start[cross]
    slope = end[cross] - origin
    y = origin[:, 1] + slope[:, 1] * (height - origin[:, 2]) / slope[:, 2]
    return round(float(np.ptp(y)), 3)


def compare(scene, depsgraph, label, name):
    obj = scene.objects[name].evaluated_get(depsgraph)
    mesh = obj.data
    mesh.calc_loop_triangles()
    count = len(mesh.vertices)
    local = np.empty((count, 3), dtype=np.float32)
    mesh.vertices.foreach_get("co", local.ravel())
    matrix = np.array(obj.matrix_world, dtype=np.float64)
    expected = local @ matrix[:3, :3].T + matrix[:3, 3]
    triangles = np.empty((len(mesh.loop_triangles), 3), dtype=np.int32)
    mesh.loop_triangles.foreach_get("vertices", triangles.ravel())

    with Path(f".local/profile/{label}.bin").open("rb") as stream:
        studio = np.fromfile(stream, "<f4", 3 * count).reshape(count, 3)
        faces = np.fromfile(stream, "<u4").reshape(-1, 3)
    if not np.array_equal(triangles, faces):
        raise ValueError(f"Connectivity mismatch for {name}")

    # Recover Blender millimetres. At +90 degrees Studio's screen axes
    # are (-Z, +Y), i.e. Blender (+Y, +Z).
    actual = studio[:, [0, 2, 1]] * np.array([1000., -1000., 1000.])
    delta = actual - expected
    error = np.linalg.norm(delta, axis=1).max()
    if not np.isfinite(error) or error > 0.001:
        raise ValueError(f"{name} mismatch: {error} mm")

    return dict(vertices=count, triangles=len(faces), max_mm=float(error),
                side_max_mm=float(np.linalg.norm(delta[:, 1:], axis=1).max()),
                depth_mm={z: section_depth(actual, faces, z) for z in (1562, 1600, 1640, 1680)})


def main(source):
    pin = json.loads(Path("tools/reference/baseline.json").read_bytes())
    with source.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != pin["inputs"]["Groom.blend"]:
            raise ValueError("Wrong study")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    scene = bpy.context.scene
    scene.frame_set(240)
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    if rig.data.pose_position != "REST":
        raise ValueError("Wrong pose")
    rig["Body fat percent"] = 17.0
    rig.update_tag()
    bpy.context.view_layer.update()
    depsgraph = bpy.context.evaluated_depsgraph_get()
    for label, name in [("skull", "Cranium"), ("jaw", "Mandible"),
                        ("skin", "Skin   |   Outer surface")]:
        print(name, json.dumps(compare(scene, depsgraph, label, name)), flush=True)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
