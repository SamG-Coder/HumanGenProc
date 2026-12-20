"""Replay the pinned Blender assembly, holding all controls except body fat fixed."""
import json
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

import bl_animation
import bpy
import numpy as np

HERE = Path(__file__).resolve().parent
LOCAL = HERE.parents[1] / ".local"
sys.path.insert(0, str(HERE.parent / "reference"))
from freeze import SKIN, digest, values

PIN = "2dd71cced6cf3a290a1811c14e5ecb59987b24a6699c2244ec39f8f57289c573"


def check(test, label):
    if not test:
        raise ValueError(label)


def positions(obj, xyz):
    mat = np.asarray(obj.matrix_world, dtype="<f4")
    world = xyz @ mat[:3, :3].T + mat[:3, 3]
    check(np.isfinite(world).all(), obj.name)
    return world


def canonical(xyz):
    return np.ascontiguousarray(xyz[:, [0, 2, 1]].astype(np.float64) / [1000, 1000, -1000], dtype="<f4")


def sample(scene, rig, base, data, percent, path):
    rig["Body fat percent"] = float(percent)
    rig.update_tag()
    bpy.context.view_layer.update()
    dg = bpy.context.evaluated_depsgraph_get()

    def evaluated(name):
        obj = scene.objects[name]
        check(obj.visible_get() and not obj.hide_render and obj.visible_camera, name)
        return obj.evaluated_get(dg)

    def same(a, offset, label):
        reference = np.frombuffer(data, a.dtype, a.size, offset)
        check(np.array_equal(reference, a.ravel()), label)
        return offset + a.nbytes

    changed = []
    displacements = []
    root_error = 0.0
    moved = 0
    with path.open("wb") as output:
        for i, entry in enumerate(base["meshes"]):
            obj = evaluated(entry["name"])
            mesh = obj.data
            check(len(mesh.vertices) == entry["vertices"] and len(mesh.polygons) == entry["polygons"], obj.name)
            check([m.name if m else None for m in mesh.materials] == entry["materials"], obj.name)
            xyz = positions(obj, values(mesh.vertices, "co", 3))
            offset = entry["offset"]
            ref = np.frombuffer(data, "<f4", xyz.size, offset).reshape(-1, 3)
            mesh.calc_loop_triangles()
            check(len(mesh.loop_triangles) == entry["triangles"], obj.name)
            offset = same(values(mesh.loop_triangles, "vertices", 3, "<i4"), offset + xyz.nbytes, obj.name)
            offset = same(values(mesh.loop_triangles, "polygon_index", 1, "<i4"), offset, obj.name)
            same(values(mesh.polygons, "material_index", 1, "<i4"), offset, obj.name)
            if obj.name == SKIN:
                skin_xyz = xyz
            if not np.array_equal(xyz, ref):
                changed.append(i)
                displacements.append(float(np.linalg.norm(xyz - ref, axis=1).max()))
                output.write(canonical(xyz))
        for entry in base["hair"]:
            obj = evaluated("Hair | " + entry["name"])
            hair = obj.data
            n, size = entry["strands"], entry["points"]
            check(len(hair.curves) == n and len(hair.points) == n * size, obj.name)
            if not n:
                continue
            check((np.diff(values(hair.curve_offset_data, "value", 1, "<i4")) == size).all(), obj.name)
            xyz = positions(obj, values(hair.points, "position", 3))
            anchors = np.column_stack([values(hair.attributes[f"Anchor {i}"].data, "value", dtype="<i4")
                                       for i in range(3)])
            weights = values(hair.attributes["Barycentric"].data, "vector", 3)
            offset = entry["offset"]
            ref = np.frombuffer(data, "<f4", xyz.size, offset).reshape(n, size, 3)
            moved += int(np.count_nonzero((xyz.reshape(n, size, 3) != ref).any(axis=(1, 2))))
            offset = same(values(hair.points, "radius"), offset + xyz.nbytes, obj.name)
            offset = same(anchors, offset, obj.name)
            same(weights, offset, obj.name)
            root = np.einsum("ij,ijk->ik", weights, skin_xyz[anchors])
            error = float(np.linalg.norm(root - xyz[::size], axis=1).max())
            check(error < 0.001, obj.name)
            root_error = max(root_error, error)
            output.write(canonical(xyz))
    if percent == 12:
        check(not changed and not moved, "Original geometry did not return")
    else:
        check(changed and moved, "Fat control did not update")
    result = dict(meshes=changed, sha256=digest(path), bytes=path.stat().st_size,
                  max_mm=displacements, moved_strands=moved, max_root_error_mm=root_error)
    print(percent, result, flush=True)
    return result


def main(source):
    manifest = LOCAL / "assembly/manifest.json"
    binary = LOCAL / "assembly/data.bin"
    check(digest(manifest) == PIN, "Unexpected manifest")
    base = json.loads(manifest.read_bytes())
    check(digest(binary) == base["data_sha256"] and digest(source) == base["source_sha256"], "Source mismatch")
    data = np.memmap(binary, dtype="u1", mode="r")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    print(bl_animation.subdivision_budget(), flush=True)
    scene = bpy.context.scene
    scene.frame_set(240)
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    check(rig.data.pose_position == "REST" and rig["Body fat percent"] == 12, "Wrong initial rig")
    folder = LOCAL / "fat"
    folder.mkdir(exist_ok=True)
    states = {}
    with TemporaryDirectory(dir=folder) as scratch:
        scratch = Path(scratch)
        for p in [*range(13, 33), 12]:
            result = sample(scene, rig, base, data, p, scratch / f"{p}.bin")
            if p != 12:
                states[str(p)] = result
        check(digest(source) == base["source_sha256"], "Source changed")
        index = dict(manifest_sha256=PIN, states=states)
        (scratch / "index.json").write_bytes(json.dumps(index, indent=2).encode())
        for p in states:
            (scratch / f"{p}.bin").replace(folder / f"{p}.bin")
        (scratch / "index.json").replace(folder / "index.json")


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
