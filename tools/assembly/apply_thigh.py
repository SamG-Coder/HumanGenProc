"""Apply the constrained tissue fit before the armature on a new Blender copy."""

import json
from pathlib import Path
import sys

import bl_animation
import bl_shape
import bpy
import numpy as np
from mathutils.bvhtree import BVHTree

sys.path.insert(0, str(Path(__file__).resolve().parent))
from leg_depth import MANIFEST, archive, digest, read_mesh, require, values
from thigh_restore import correct, volume


def assign(data, p):
    data.foreach_set("co", np.ascontiguousarray(p, dtype="<f4").ravel())


def geometry(mesh):
    mesh.calc_loop_triangles()
    return values(mesh.vertices, "co", 3), values(mesh.loop_triangles, "vertices", 3, "<i4")


def tree(p, f):
    return BVHTree.FromPolygons(p, f, all_triangles=True)


def run(source, fit, out):
    manifest, binary = archive("assembly/manifest", MANIFEST)
    rows = manifest["meshes"]
    require(digest(source) == manifest["source_sha256"], "Wrong original")
    require(out.suffix == ".blend" and not out.exists(), "Use a fresh copy")
    model = json.loads(fit.read_bytes())
    require(
        model["bounds"] == [508, 826, 35, 65, 155, 185]
        and model["weights"] == [0, 16.734285, 0, 0, 67.422452],
        "Recheck calibration",
    )
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    bl_animation.subdivision_budget()
    log = {"preflight": bl_shape.command("shape", "preflight", {})}
    require(not log["preflight"]["risks"], "Review subdivision")
    scene = bpy.context.scene
    skin = scene.objects[rows[1652]["name"]]
    keys = skin.data.shape_keys
    base, faces = geometry(skin.data)
    require(
        len(keys.key_blocks) == 21 and np.array_equal(base, values(keys.reference_key.data, "co", 3)),
        "Wrong skin",
    )
    before = base.astype(float)
    after = correct(before, model)
    changes = []
    for r in rows:
        if not r["layer"].startswith("T04 "):
            continue
        p, _ = read_mesh(binary, r)
        if np.abs(p[:, 0]).max() >= 185 or p[:, 2].min() >= 826:
            continue
        moved = correct(p.astype(float), model).astype("<f4")
        if np.array_equal(moved, p):
            continue
        obj = scene.objects[r["name"]]
        require(
            obj.data.users == 1
            and not obj.data.shape_keys
            and np.allclose(values(obj.data.vertices, "co", 3), p, rtol=0, atol=0.001),
            obj.name,
        )
        changes.append((obj, p, moved))
    names = [o.name for o, _, _ in changes]
    require(set(model["cm3"]).issubset(names), "Missing quadriceps")

    def checks():
        return dict(
            section=bl_shape.section("Rectus femoris muscle.l", [550, 610, 670, 730, 790]),
            gap=bl_shape.gap("Rectus femoris muscle.l", "Femur - left"),
            audit=bl_shape.audit(objects=names, intersections=True),
        )

    log["before"] = checks()
    log["skin"] = []
    # Reconstruct each cumulative state before taking differences again.
    # Each increment is relative to the basis, not the preceding key.
    original_base = before.copy()
    target = after.copy()
    for i, key in enumerate(keys.key_blocks):
        if i:
            require(key.relative_key == keys.reference_key and key.value == 0, key.name)
            before += values(key.data, "co", 3) - original_base
            previous = after
            after = correct(before, model)
            assign(key.data, target + (after - previous))
        changed = np.flatnonzero(after[:, 1] != before[:, 1])
        log["skin"].append([12 + i, len(changed), float((before - after)[:, 1].max())])
    assign(keys.reference_key.data, target)
    assign(skin.data.vertices, target)
    skin.data.update()
    for obj, p, moved in changes:
        assign(obj.data.vertices, moved)
        obj.data.update()
    bpy.context.view_layer.update()
    log["after"] = checks()
    log["changed"] = names
    out.with_suffix(".json").write_text(json.dumps(log, indent=2, default=str))
    bpy.ops.wm.save_as_mainfile(filepath=str(out), copy=True, relative_remap=True)
    bpy.ops.wm.open_mainfile(filepath=str(out), use_scripts=False)
    bl_animation.subdivision_budget()
    scene = bpy.context.scene
    skin = scene.objects[skin_name := rows[1652]["name"]]
    require(np.array_equal(values(skin.data.vertices, "co", 3), target.astype("<f4")), skin_name)
    for name in names:
        for m in scene.objects[name].modifiers:
            if m.type == "SUBSURF":
                m.show_viewport = True
                m.levels = m.render_levels
    dg = bpy.context.evaluated_depsgraph_get()
    vols = {}
    groups = []
    for name in names:
        v, f = geometry(scene.objects[name].evaluated_get(dg).data)
        groups.append((v, f))
        if name in model["cm3"]:
            vols[name] = float(volume(v.astype(float), f))
    log["reopened_cm3"] = vols
    vertices, triangles = zip(*groups)
    support = tree(
        np.vstack(vertices),
        np.vstack([f + i for i, f in zip(np.cumsum([0] + list(map(len, vertices[:-1]))), triangles)]),
    )
    log["overlap_pairs"] = []
    p = target.astype("<f4")
    for i, key in enumerate(skin.data.shape_keys.key_blocks):
        if i:
            p += values(key.data, "co", 3) - target.astype("<f4")
        log["overlap_pairs"].append(len(support.overlap(tree(p, faces))))
    out.with_suffix(".json").write_text(json.dumps(log, indent=2, default=str))
    require(digest(source) == manifest["source_sha256"], "Source changed")
    print(len(names), vols, log["overlap_pairs"], flush=True)


if __name__ == "__main__":
    run(*(Path(x).resolve() for x in sys.argv[1:4]))
