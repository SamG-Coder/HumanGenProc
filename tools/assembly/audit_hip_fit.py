"""Compare original T09 skinning with the exact exported rest and composition streams.

Run BlenderCLI with the pinned Groom.blend. Optionally supply the private
walk directory to check all body compositions against the recovered stride.
Writes aggregate measurements under .local. Never removes a modifier, renders
a frame, exports the original skin or writes a Blender scene.
"""
import json
import sys
from pathlib import Path

import bl_animation
import bpy
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from extract_normals import EDITABLE, digest, require, values, world

ROOT = HERE.parents[1]
LOCAL = ROOT / ".local"
SKIN = 1652
GROUPS = ("Femur", "Hip bone", "Patella", "Tibia")


def skinning(skin):
    ids = {skin.vertex_groups[f"{group} - {side}"].index: k
           for k, group in enumerate(GROUPS) for side in ("left", "right")}
    weights = np.zeros((len(skin.data.vertices), len(GROUPS)))
    for point in skin.data.vertices:
        for influence in point.groups:
            if influence.group in ids:
                weights[point.index, ids[influence.group]] += influence.weight
    return weights


def band_summary(xyz, weights):
    # Vertex means, not area-weighted means. Exclude forearms and hands by
    # joint assignment, never by assuming a constant waist width.
    x, _, z = xyz.T
    leg = weights.sum(axis=1) > 0.5
    bands = []
    for y in [525, 575, 610, 625, 670, 710, 750, 800, 850, 900]:
        region = leg & (np.abs(z - y) < 6)
        entry = {"heightMm": y}
        for name, mask in [("all", region), ("medial", region & (np.abs(x) < 55)),
                           ("lateral", region & (np.abs(x) >= 115))]:
            if mask.any():
                entry[name] = dict(vertices=int(mask.sum()),
                                   **dict(zip(GROUPS, weights[mask].mean(axis=0).round(6).tolist())))
        bands.append(entry)
    return bands


def check(source, work=None):
    pin = json.loads((HERE.parent / "reference/baseline.json").read_bytes())
    manifest = json.loads((LOCAL / "assembly/manifest.json").read_bytes())
    require(digest(source) == manifest["source_sha256"] == pin["inputs"]["Groom.blend"], "Unknown scene")
    if work is not None:
        from walk_contacts import Sweep
        require(work.resolve().is_relative_to(LOCAL.resolve()), "Use a private walk directory")
        sweep = Sweep(work)
        recovery = np.load(work / "thigh.npz")
        rows = sweep.base.copy()
        at = np.searchsorted(sweep.ids, recovery["ids"])
        require(np.array_equal(rows[at], recovery["original"]), "Changed thigh binding")
        rows[at] = recovery["corrected"]
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    bl_animation.subdivision_budget()
    scene = bpy.context.scene
    scene.frame_set(pin["frame"])
    rig = next(obj for obj in scene.objects if obj.type == "ARMATURE")
    require(rig.data.pose_position == "REST" and rig["Body fat percent"] == 12., "Unexpected pose")
    row = manifest["meshes"][SKIN]
    skin = scene.objects[row["name"]]
    last = skin.modifiers[-1]
    require(last.name == "Privacy blur" and last.show_render and last.show_viewport, "Unexpected skin stack")
    require(any(n.bl_idname == "GeometryNodeSeparateGeometry" for n in last.node_group.nodes),
            "Missing geometry separation")
    matrix = np.array(skin.matrix_world, dtype="<f4")
    original = world(values(skin.data.vertices, "co", 3), matrix)
    attr = skin.data.attributes["Privacy region"]
    covered = values(attr.data, "value", 1, bool).reshape(-1)
    require(attr.domain == "POINT" and len(covered) == len(original), "Unknown mask domain")
    weights = skinning(skin)
    offset = 12 * sum(manifest["meshes"][i]["vertices"] for i in EDITABLE if i < SKIN)
    shapes = skin.data.shape_keys
    report = dict(source=pin["inputs"]["Groom.blend"], frame=scene.frame_current, pose="REST",
                  rawVertices=len(original), rawTriangles=len(skin.data.loop_triangles),
                  maskedPoints=int(covered.sum()), evaluatedVertices=row["vertices"],
                  evaluatedTriangles=row["triangles"], finalModifier=last.name, compositions=[])
    for percent in range(12, 33):
        rig["Body fat percent"] = float(percent)
        rig.update_tag()
        bpy.context.view_layer.update()
        obj = skin.evaluated_get(bpy.context.evaluated_depsgraph_get())
        mesh = obj.data
        xyz = world(values(mesh.vertices, "co", 3), np.array(obj.matrix_world, dtype="<f4"))
        require(len(xyz) == row["vertices"] and len(mesh.loop_triangles) == row["triangles"],
                f"Unexpected T09 layout at {percent}")
        # At rest the archive stores Blender millimetres. Composition files
        # use metres in the renderer coordinate system.
        if percent == 12:
            path, start, expected = LOCAL / "assembly/data.bin", row["offset"], xyz
        else:
            path, start = LOCAL / f"fat/{percent}.bin", offset
            expected = np.ascontiguousarray(
                xyz[:, [0, 2, 1]].astype(np.float64) / [1000, 1000, -1000], dtype="<f4")
        with path.open("rb") as handle:
            handle.seek(start)
            require(handle.read(expected.nbytes) == expected.tobytes(), f"Capture changed at {percent}")
        # The final modifier inserts a helper with six flat faces. Account
        # for it separately from the original skin and the open eye rims.
        smooth = values(mesh.polygons, "use_smooth", 1, bool).ravel()
        starts = values(mesh.polygons, "loop_start", 1, "<i4").ravel()
        slots = values(mesh.loops, "vertex_index", dtype="<i4").ravel()
        keep = np.repeat(smooth, np.diff(starts, append=len(slots)))
        box = np.unique(slots[~keep])
        require(len(box) == 8 and not np.isin(slots[keep], box).any(), "Unexpected fitting helper")
        report["fittingPoints"] = len(box)
        current = original.copy()
        for key in shapes.key_blocks:
            if key != shapes.reference_key and key.value != 0:
                current += key.value * ((values(key.data, "co", 3) -
                                         values(key.relative_key.data, "co", 3)) @ matrix[:3, :3].T)
        if work is not None:
            surface = current[:, [0, 2, 1]] * [1, 1, -1]
            hits = sweep.measure(rows, [surface])
            require(not hits, f"Thigh contact at {percent}% on {len(hits)} vertices")
            print("Intersection-free hip and thigh sweep", percent, len(sweep.poses), flush=True)
        span = current[covered, 2]
        report["compositions"].append(dict(percent=percent, exactExport=True,
                                           maskedHeightMm=[float(span.min()), float(span.max())],
                                           weightBands=band_summary(current, weights)))
    require(digest(source) == report["source"], "Source changed during inspection")
    return report


if __name__ == "__main__":
    result = check(Path(sys.argv[1]).resolve(), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    print(json.dumps({k: v for k, v in result.items() if k != "compositions"}))
    dest = LOCAL / "hip-fit-audit.json"
    dest.write_text(json.dumps(result, allow_nan=False, indent=2) + "\n", encoding="utf-8")
    print("Verified all 21 T09 exports against Blender", dest)
