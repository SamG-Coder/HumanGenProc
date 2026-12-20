"""Capture complete posed walk snapshots using the evaluated source modifiers."""
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

import bl_animation
import bpy
import numpy as np

HERE = Path(__file__).resolve().parent
LOCAL = HERE.parents[1] / ".local"
sys.path.insert(0, str(HERE.parent / "assembly"))
from export import SKIN, digest, fingerprint, require, values, world, write

MANIFEST = "2dd71cced6cf3a290a1811c14e5ecb59987b24a6699c2244ec39f8f57289c573"


def canonical(points):
    return (points[:, [0, 2, 1]].astype(np.float64) * [0.001, 0.001, -0.001]).astype("<f4")


def read(base, offset, count, dtype="<f4", width=3):
    return np.frombuffer(base, dtype=dtype, count=width*count, offset=offset).reshape(-1, width)


def evaluated(scene, dg, name):
    original = scene.objects[name]
    require(original.visible_get() and original.visible_camera and not original.hide_render, name)
    return original.evaluated_get(dg)


def capture(scene, frame, base, manifest, topology, path):
    scene.frame_set(frame)
    dg = bpy.context.evaluated_depsgraph_get()
    stats, changed, triangulated = {}, [], []
    with path.open("wb") as stream:
        for i, m in enumerate(manifest["meshes"]):
            obj = evaluated(scene, dg, m["name"])
            mesh = obj.data
            require(m["vertices"] == len(mesh.vertices), m["name"])
            require(m["materials"] == [mat.name if mat else None for mat in mesh.materials], obj.name)
            loops = values(mesh.loops, "vertex_index", dtype="<i4")
            starts = values(mesh.polygons, "loop_start", dtype="<i4")
            slots = values(mesh.polygons, "material_index", dtype="<i4")
            key = fingerprint(loops, starts, slots)
            require(topology.setdefault(i, key) == key, "Topology drift " + obj.name)
            mesh.calc_loop_triangles()
            tris = values(mesh.loop_triangles, "vertices", 3, "<i4")
            orig = read(base, m["offset"] + 12*m["vertices"], m["triangles"], "<i4")
            if not np.array_equal(orig, tris):
                triangulated.append(i)
            xyz = world(values(mesh.vertices, "co", 3), np.array(obj.matrix_world, "<f4"))
            if obj.name == SKIN:
                skin = xyz
            before = read(base, m["offset"], len(xyz))
            layer = stats.setdefault(m["layer"], dict(count=0, changed=0, max_mm=0.0))
            layer["count"] += 1
            if not np.array_equal(before, xyz):
                layer["changed"] += 1
                layer["max_mm"] = max(layer["max_mm"], float(np.linalg.norm(xyz-before, axis=1).max()))
                changed.append(i)
                write(stream, canonical(xyz))

        drift = 0.0
        for h in manifest["hair"]:
            obj = evaluated(scene, dg, "Hair | " + h["name"])
            curves = obj.data
            n, k = h["strands"], h["points"]
            require(len(curves.curves) == n and len(curves.points) == n*k, obj.name)
            if n == 0:
                continue
            offsets = values(curves.curve_offset_data, "value", dtype="<i4")
            require(np.all(np.diff(offsets) == k), obj.name)
            offset = h["offset"] + 16*n*k
            ix = read(base, offset, n, "<i4")
            w = read(base, offset + 12*n, n)
            anchors = np.column_stack([values(curves.attributes[f"Anchor {j}"].data, "value", dtype="<i4")
                                       for j in range(3)])
            weights = values(curves.attributes["Barycentric"].data, "vector", 3)
            require(np.array_equal(ix, anchors) and np.array_equal(w, weights), obj.name)
            require(np.array_equal(values(curves.points, "radius"),
                                   read(base, h["offset"] + 12*n*k, n*k, width=1).ravel()), obj.name)
            xyz = world(values(curves.points, "position", 3), np.array(obj.matrix_world, "<f4"))
            roots = np.einsum("ij,ijk->ik", w, skin[ix])
            drift = max(drift, float(np.linalg.norm(roots-xyz[::k], axis=1).max()))
            write(stream, canonical(xyz))
    print(frame, len(changed), "retriangulated", len(triangulated), "drift mm", drift, flush=True)
    require(drift <= 0.001, "Root drift")
    return (dict(meshes=changed, sha256=digest(path), bytes=path.stat().st_size),
            dict(layers=stats, retriangulated=triangulated, max_root_mm=drift))


def main(source):
    meta = LOCAL / "assembly/manifest.json"
    binary = LOCAL / "assembly/data.bin"
    require(digest(meta) == MANIFEST, "Manifest mismatch")
    manifest = json.loads(meta.read_bytes())
    require(digest(source) == manifest["source_sha256"] and digest(binary) == manifest["data_sha256"],
            "Invalid input hash")
    base = np.memmap(binary, dtype="u1", mode="r")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    print(bl_animation.subdivision_budget(), flush=True)
    scene = bpy.context.scene
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    print(scene.frame_start, scene.frame_end, scene.render.fps, rig.data.pose_position, flush=True)
    require(rig.data.pose_position == "REST" and rig["Body fat percent"] == 12, "Unexpected rest")
    out = LOCAL / "motion"
    out.mkdir(exist_ok=True)
    states, audit, topology = {}, {}, {}
    with TemporaryDirectory(dir=out) as temp:
        folder = Path(temp)
        neutral, rest = capture(scene, 240, base, manifest, topology, folder / "neutral")
        require(not neutral["meshes"] and not rest["retriangulated"], "Neutral mismatch")
        rig.data.pose_position = "POSE"
        for frame in (1, 18, 35):
            state, stats = capture(scene, frame, base, manifest, topology, folder / f"{frame}.bin")
            require(stats["layers"]["T04   Muscles and tendons"]["max_mm"] > 1, "No muscle motion")
            states[str(frame)], audit[str(frame)] = state, stats
        require(len({s["sha256"] for s in states.values()}) == 3, "Identical poses")
        require(digest(source) == manifest["source_sha256"], "Source changed")
        (folder / "audit.json").write_bytes(json.dumps(audit, indent=2).encode())
        (folder / "index.json").write_bytes(json.dumps(dict(states=states), separators=(",", ":")).encode())
        for name in [*(f"{f}.bin" for f in states), "audit.json", "index.json"]:
            (folder / name).replace(out / name)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
