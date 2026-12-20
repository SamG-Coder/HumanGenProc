"""Extract post-armature render positions and normals for the frozen state suite."""
import io
import json
from collections import Counter
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

import bpy
import bl_animation
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "quality_mesh"))
from export_render import BASE, LOCAL, digest, inspect_base, record, require

from export import fingerprint, values
sys.path.insert(0, str(HERE))
from triangles import patch

RENDER = "6d0e0d009800787c6d808f80dd470d1eb17a773ffae17541c8e96198f36e7eb5"
EYES = dict(converge=351, left=256, right=273, up=291, down=310)


def snapshot(scene, path, indices, render, base, binary, rest, neutral=False):
    swaps = {}
    dg = bpy.context.evaluated_depsgraph_get()
    with path.open("wb") as f:
        for index in indices:
            info = render[index]
            source = base[index]
            obj = scene.objects[source["name"]]
            require(obj.visible_get() and obj.visible_camera and not obj.hide_render, obj.name)
            buffer = io.BytesIO()
            actual = record(buffer, obj.evaluated_get(dg), index, source, info["polygons"], Counter())
            require(dict(actual, offset=info["offset"]) == info, "Layout drift " + obj.name)
            raw = buffer.getbuffer()
            start = info["offset"]
            end = start + len(raw)
            edge = info["vertices"] * 12
            # Compare every index and material byte between the two vector fields.
            mesh = obj.evaluated_get(dg).data
            loops = fingerprint(values(mesh.loops, "vertex_index", dtype="<i4"),
                                values(mesh.polygons, "loop_start", dtype="<i4"))
            if neutral:
                rest[index] = loops
            require(rest[index] == loops, "Loop drift " + obj.name)
            split = edge + 12 * info["triangles"]
            require(raw[split:-edge] == binary[start+split:end-edge], "Face or slot drift " + obj.name)
            if raw[edge:split] != binary[start+edge:start+split]:
                require(not neutral, "Rest split drift " + obj.name)
                a = np.frombuffer(raw[edge:split], "<u4").reshape(-1, 6)
                b = np.frombuffer(binary[start+edge:start+split], "<u4").reshape(-1, 6)
                mask = np.any(a != b, axis=1)
                require(np.all((a[mask, :, None] == b[mask, None, :]).any(axis=2)) and
                        np.all((b[mask, :, None] == a[mask, None, :]).any(axis=2)), obj.name)
                triangles = a.reshape(-1, 3)
                rows = np.flatnonzero(np.any(triangles != b.reshape(-1, 3), axis=1))
                swaps[index] = patch(index, np.column_stack((rows, triangles[rows])))
            if neutral:
                continue
            xyz = np.frombuffer(raw[:edge], dtype="<f4").reshape(-1, 3)
            normals = np.frombuffer(raw[-edge:], dtype="<f4").reshape(-1, 3)
            f.write((xyz[:, [0, 2, 1]].astype("f8") * [0.001, 0.001, -0.001]).astype("<f4", order="C"))
            f.write((normals[:, [0, 2, 1]] * [1., 1., -1.]).astype("<f4", order="C"))
        for payload in swaps.values():
            f.write(payload)
    return dict(meshes=indices, sha256=digest(path), bytes=path.stat().st_size)


def main(source):
    manifest = LOCAL / "assembly/manifest.json"
    quality = LOCAL / "quality_mesh/render.json"
    data = quality.with_suffix(".bin")
    require(digest(manifest) == BASE and digest(quality) == RENDER, "Unrecognized reference")
    assembly = json.loads(manifest.read_bytes())
    render = json.loads(quality.read_bytes())
    require(digest(data) == render["data_sha256"] and digest(source) == assembly["source_sha256"],
            "Wrong source files")
    binary = memoryview(np.memmap(data, dtype="u1", mode="r"))
    base = assembly["meshes"]
    meshes = {m["index"]: m for m in render["meshes"]}
    states = json.loads((HERE.parents[1] / "crates/assembly/src/states.json").read_bytes())
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    print(bl_animation.subdivision_budget(), flush=True)
    scene = bpy.context.scene
    scene.frame_set(240)
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    changed, _ = inspect_base(scene, base)
    require([i for i, _ in changed] == list(meshes), "Unexpected subdivision targets")
    for i in meshes:
        mod = scene.objects[base[i]["name"]].modifiers[-1]
        mod.levels = mod.render_levels
        mod.show_viewport = True
    bpy.context.view_layer.update()
    out = LOCAL / "render_states"
    out.mkdir(exist_ok=True)
    index = {}
    with TemporaryDirectory(dir=out) as temp:
        folder = Path(temp)
        rest = {}
        snapshot(scene, folder / "neutral", list(meshes), meshes, base, binary, rest, True)
        print("neutral passed", flush=True)
        for family, frames in [("eyes", EYES), ("motion", {"1": 1, "18": 18, "35": 35})]:
            (folder / family).mkdir()
            (out / family).mkdir(exist_ok=True)
            if family == "motion":
                scene.frame_set(240)
                rig.data.pose_position = "POSE"
            for label, frame in frames.items():
                key = f"{family}/{label}"
                scene.frame_set(frame)
                if family == "eyes" and rig["Body fat percent"] != 12:
                    rig["Body fat percent"] = 12.
                    rig.update_tag()
                    bpy.context.view_layer.update()
                require(rig["Body fat percent"] == 12, "Wrong body composition")
                ids = sorted(set(states[key]["meshes"]).intersection(meshes))
                path = folder / (key + ".bin")
                entry = snapshot(scene, path, ids, meshes, base, binary, rest)
                index[key] = entry
                print(key, len(ids), entry["sha256"], entry["bytes"], flush=True)
        require(digest(source) == assembly["source_sha256"], "Source changed")
        (folder / "index.json").write_bytes(json.dumps(index, separators=(",", ":")).encode())
        require(digest(folder / "index.json") == "61934802068b65b61f6440c44c41fece60befd18aa18104a0dbaf4ea28c3f578",
                "Unexpected render state fingerprint")
        for name in [*(key + ".bin" for key in index), "index.json"]:
            if not (out / name).exists() or digest(out / name) != digest(folder / name):
                (folder / name).replace(out / name)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
