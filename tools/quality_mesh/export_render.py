"""Capture actual Blender level-one Catmull-Clark geometry without starting a render."""
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path
from tempfile import TemporaryDirectory

import bpy
import bl_animation
import numpy as np

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE.parent / "assembly"))
from export import digest, require, values, write, world

BASE = "2dd71cced6cf3a290a1811c14e5ecb59987b24a6699c2244ec39f8f57289c573"
LOCAL = ROOT / ".local"


def inspect_material(material):
    nodes = material.node_tree
    if not nodes:
        return (False, False)
    outputs = [n for n in nodes.nodes if n.type == "OUTPUT_MATERIAL" and n.is_active_output]
    bump = any(n.type == "BUMP" and n.outputs[0].is_linked for n in nodes.nodes)
    return (bump, any(n.inputs["Displacement"].is_linked for n in outputs))


def inspect_base(scene, rows):
    require(not scene.render.use_simplify, "Unexpected render simplification")
    dg = bpy.context.evaluated_depsgraph_get()
    report = defaultdict(Counter)
    changed = []
    for index, row in enumerate(rows):
        name = row["name"]
        o = scene.objects[name]
        require(o.visible_get() and not o.hide_render and o.visible_camera, name)
        mesh = o.evaluated_get(dg).data
        require(len(mesh.vertices) == row["vertices"] and len(mesh.polygons) == row["polygons"], name)
        counters = report[row["layer"]]
        counters.update(objects=1, base_vertices=row["vertices"], base_triangles=row["triangles"])
        counters[mesh.normals_domain] += 1
        uses = [inspect_material(m) for m in mesh.materials if m is not None]
        counters["bump_material_objects"] += int(any(b for b, _ in uses))
        counters["displaced_material_objects"] += int(any(d for _, d in uses))
        counters["uv_objects"] += int(bool(mesh.uv_layers))
        for mod in o.modifiers:
            if mod.type == "SUBSURF":
                require(mod == o.modifiers[-1] and mod.show_render and not mod.show_viewport and
                        mod.subdivision_type == "CATMULL_CLARK" and mod.render_levels == 1 and
                        mod.levels == 0 and not mod.use_limit_surface, name)
                changed.append((index, len(mesh.loops)))
                counters["subdivided"] += 1
            else:
                require(mod.show_viewport == mod.show_render, name)
    require(len(changed) == 457 and len(report) == 25, "Unexpected affected layers")
    return changed, report


def record(stream, ev, index, row, loops, counters):
    mesh = ev.data
    require(mesh.normals_domain == "POINT", ev.name)
    require(len(mesh.polygons) == loops, f"Subdivision count mismatch: {ev.name}")
    require([m.name if m else None for m in mesh.materials] == row["materials"], ev.name)
    mat = np.array(ev.matrix_world, dtype="<f4")
    positions = world(values(mesh.vertices, "co", 3), mat)
    normals = values(mesh.vertex_normals, "vector", 3) @ np.linalg.inv(mat[:3, :3])
    length = np.linalg.norm(normals, axis=1)
    require(np.isfinite(length).all(), ev.name)
    counters["zero_normals"] += int((length == 0).sum())
    normals /= np.where(length == 0, 1, length)[:, None]
    mesh.calc_loop_triangles()
    tris = values(mesh.loop_triangles, "vertices", 3, "<i4")
    faces = values(mesh.loop_triangles, "polygon_index", dtype="<i4")
    slots = values(mesh.polygons, "material_index", dtype="<i4")
    require(len(tris) == 2 * loops and tris.max() < len(positions), ev.name)
    require(np.all(np.bincount(faces, minlength=loops) == 2), ev.name)
    require(all(0 <= j < len(row["materials"]) and row["materials"][j] for j in np.unique(slots)), ev.name)
    counters.update(added_vertices=len(positions) - row["vertices"],
                    added_triangles=len(tris) - row["triangles"],
                    added_polygons=loops - row["polygons"])
    result = dict(row, index=index, offset=stream.tell(), vertices=len(positions),
                  polygons=loops, triangles=len(tris))
    write(stream, positions, tris, faces, slots, normals)
    return result


def main(source):
    path = LOCAL / "assembly/manifest.json"
    require(digest(path) == BASE, "Run pinned assembly export first")
    base = json.loads(path.read_bytes())
    require(digest(source) == base["source_sha256"], "Incorrect Blender source")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    print(bl_animation.subdivision_budget(), flush=True)
    scene = bpy.context.scene
    scene.frame_set(240)
    rows = base["meshes"]
    changed, report = inspect_base(scene, rows)
    for index, _ in changed:
        mod = scene.objects[rows[index]["name"]].modifiers[-1]
        mod.levels = mod.render_levels
        mod.show_viewport = True
    bpy.context.view_layer.update()
    dg = bpy.context.evaluated_depsgraph_get()
    out = LOCAL / "quality_mesh"
    out.mkdir(exist_ok=True)
    with TemporaryDirectory(dir=out) as tmp:
        binary = Path(tmp) / "render.bin"
        records = []
        with binary.open("wb") as stream:
            for index, loops in changed:
                row = rows[index]
                ev = scene.objects[row["name"]].evaluated_get(dg)
                records.append(record(stream, ev, index, row, loops, report[row["layer"]]))
        require(digest(source) == base["source_sha256"], "Source was modified")
        data = dict(version=1, source_sha256=base["source_sha256"], base_manifest_sha256=BASE,
                    data_sha256=digest(binary), meshes=records)
        manifest = Path(tmp) / "render.json"
        manifest.write_bytes(json.dumps(data, separators=(",", ":")).encode())
        total = sum(report.values(), Counter())
        summary = dict(layers=report, total=total, manifest_sha256=digest(manifest),
                       data_sha256=data["data_sha256"], size=binary.stat().st_size)
        print(total, summary["manifest_sha256"], summary["size"], flush=True)
        for p in (binary, manifest):
            if not (out / p.name).exists() or digest(out / p.name) != digest(p):
                p.replace(out / p.name)
        (out / "summary.json").write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n",
                                          encoding="utf8", newline="\n")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
