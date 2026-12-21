"""Extract the original PSN 511 walk and skin bindings from the pinned scene.

Run through BlenderCLI. Only the private work folder receives intermediate
arrays. No changes are saved to the scene. Exclude those arrays from packages.
"""
import json
import sys
from pathlib import Path

import bl_animation
import bpy
import numpy as np
from mathutils import Matrix

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import walk_skeleton
from walk_skeleton import FIRST, PERIOD
from walk_attachment import capture_32
from walk_composition import capture_arms
from extract_normals import MANIFEST, digest, require, values, world

LOCAL = HERE.parents[1] / ".local"
BASIS = np.array([[1., 0., 0.], [0., 0., 1.], [0., -1., 0.]])
SAMPLES = PERIOD
SKIN = 1652


def surface(obj):
    mesh = obj.data
    xyz = world(values(mesh.vertices, "co", 3), np.asarray(obj.matrix_world, dtype="<f4"))
    return (xyz @ BASIS.T / 1000).astype("<f4")


def weights(obj, names):
    require([g.name for g in obj.vertex_groups] == names, "Group order changed")
    w = np.zeros((len(obj.data.vertices), len(names)), dtype="<f4")
    for v in obj.data.vertices:
        for g in v.groups:
            w[v.index, g.group] = g.weight
    require(np.isfinite(w).all() and w.min() >= 0 and w.max() <= 1, "Invalid binding")
    return w


def capture_bind(skin, obj, names, manifest, work, corrected):
    # Preserve the source's skin groups in the exact vertex order of the
    # renderer, including the split at each original material boundary.
    row = manifest["meshes"][SKIN]
    with (LOCAL / "assembly/data.bin").open("rb") as data:
        data.seek(row["offset"])
        rest = np.fromfile(data, "<f4", count=row["vertices"] * 3).reshape(-1, 3)
        tri = np.fromfile(data, "<u4", count=row["triangles"] * 3).reshape(-1, 3)
        poly = np.fromfile(data, "<u4", count=len(tri))
        slot = np.fromfile(data, "<u4", count=row["polygons"])
    mesh = obj.data
    mesh.calc_loop_triangles()
    require(np.array_equal(values(mesh.loop_triangles, "vertices", 3, "<i4"), tri), "Triangle drift")
    require(np.array_equal(values(mesh.loop_triangles, "polygon_index", 1, "<i4").ravel(), poly)
            and np.array_equal(values(mesh.polygons, "material_index", 1, "<i4").ravel(), slot),
            "Material order drift")
    expected = (rest @ BASIS.T / 1000).astype("<f4")
    delta = np.linalg.norm(surface(obj) - expected, axis=1) * 1000
    # Retagging the armature can round the evaluated rest surface by one
    # float step. Keep the exact original rest stream in the renderer.
    require(delta.max() <= (.00025 if corrected else 0), "Rest mismatch")
    print("Peak evaluated rest shift mm", delta.max(), flush=True)
    remap = tri * len(row["materials"]) + slot[poly, None]
    first = np.unique(remap.ravel(), return_index=True)[1]
    order = tri.ravel()[np.sort(first)]
    w = weights(obj, names)
    require(not w[:8].any() and np.allclose(w[8:].sum(1), 1, atol=1e-5), "Incomplete skin weights")
    # At higher compositions the guard and little fingers overlap in
    # rest space. Only exempt verified arm vertices in the renderer.
    for start, stop, side in [(5265, 6363, "right"), (43578, 44938, "left")]:
        groups = {names[i] for i in w[start:stop].argmax(axis=1)}
        allowed = {"Humerus", "Ulna", "Scapula", "distal hand phalanx 5", "Metacarpal 5",
                   "proximal hand phalanx 5"}
        require(groups <= {f"{name} - {side}" for name in allowed}, "Changed arm vertex order")
    if corrected:
        original = np.load(work / "skin.npz")
        require(np.array_equal(original["xyz"], expected) and
                np.array_equal(original["order"], order), "Rest geometry changed")
        np.save(work / "bound.npy", w)
        return
    np.savez(work / "skin.npz", weights=w, xyz=surface(obj), order=order, names=names)
    # Only for automatic transfer to existing attachments. No region is
    # re-modelled. The packaged skin retains its eight fitting vertices.
    skin.data.calc_loop_triangles()
    np.savez(work / "raw.npz", xyz=surface(skin), weights=weights(skin, names),
             triangles=values(skin.data.loop_triangles, "vertices", 3, "<i4"))
    print("Original influences", len(names), "render vertices", len(order), flush=True)


def dual_quaternion(arm, name):
    b = arm.pose.bones[name]
    mat = np.asarray(arm.matrix_world @ b.matrix @ b.bone.matrix_local.inverted()
                     @ arm.matrix_world.inverted())
    r = BASIS @ mat[:3, :3] @ BASIS.T
    require(np.allclose(r.T @ r, np.eye(3), atol=0.0001) and np.linalg.det(r) > 0, name)
    q = Matrix(r).to_quaternion()
    d = np.array([q.x, q.y, q.z, q.w])
    require(d[3] > 0, "Unexpected quaternion hemisphere")
    t = BASIS @ mat[:3, 3] / 2000
    return np.stack([d, np.r_[np.cross(t, d[:3]) + d[3]*t, -np.dot(t, d[:3])]])


def rebind(skin, names, work):
    # Apply only the recovered four channels to the unsaved evaluation copy.
    patch = np.load(work / "thigh.npz")
    ids, groups = patch["ids"], patch["groups"]
    original, corrected = patch["original"], patch["corrected"]
    require([names[g] for g in groups] == ["Femur - left", "Femur - right",
            "Hip bone - left", "Hip bone - right"], "Changed thigh groups")
    existing = weights(skin, names)[ids[:, None], groups]
    require(np.array_equal(existing, original) and np.isfinite(corrected).all()
            and corrected.min() >= 0 and np.allclose(corrected.sum(1), original.sum(1), atol=1e-6),
            "Incompatible tissue recovery")
    for col, group in enumerate(groups):
        channel = skin.vertex_groups[int(group)]
        for i in np.flatnonzero(original[:, col] != corrected[:, col]):
            channel.add([int(ids[i])], float(corrected[i, col]), "REPLACE")
    skin.update_tag()
    bpy.context.view_layer.update()
    require(np.array_equal(weights(skin, names)[ids[:, None], groups], corrected),
            "Blender did not apply the recovered influences")


def extract(path, work, corrected=False):
    base = LOCAL / "assembly/manifest.json"
    require(digest(base) == MANIFEST, "Wrong assembly manifest")
    manifest = json.loads(base.read_bytes())
    require(manifest["source_sha256"] == digest(path), "Wrong Groom.blend")
    require(work.resolve().is_relative_to(LOCAL.resolve()), "Use a private work directory")
    work.mkdir(exist_ok=True, parents=True)
    keys, joints = walk_skeleton.capture(path.parents[1] / "PSN511-motion/PSN511-walking.blend", work)
    bpy.ops.wm.open_mainfile(filepath=str(path), use_scripts=False)
    bl_animation.subdivision_budget()
    scene = bpy.context.scene
    scene.frame_set(manifest["frame"])
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    skin = scene.objects[manifest["meshes"][SKIN]["name"]]
    require(scene.render.fps == 30 and rig.data.pose_position == "REST" and
            rig["Body fat percent"] == 12 and rig.animation_data.action.name.strip().endswith("Walking"),
            "Unexpected action")
    armature = next(m for m in skin.modifiers if m.type == "ARMATURE")
    require(armature.object == rig and armature.use_deform_preserve_volume and
            skin.modifiers[-1].name == "Privacy blur" and skin.modifiers[-1].show_viewport,
            "Unexpected skin stack")
    names = [g.name for g in skin.vertex_groups]
    require(len(names) == 180 and all(rig.data.bones[n].use_deform for n in names), "Changed bone set")
    if corrected:
        source = surface(skin)
        rebind(skin, names, work)
        require(np.array_equal(source, surface(skin)), "Base shape changed")
    obj = skin.evaluated_get(bpy.context.evaluated_depsgraph_get())
    require(all(scene.objects[n].parent == rig and scene.objects[n].parent_type == "BONE"
                and scene.objects[n].parent_bone == n for n in names), "Unexpected bone parent")
    capture_bind(skin, obj, names, manifest, work, corrected)
    topology = values(obj.data.edges, "vertices", 2, "<i4")
    if not corrected:
        np.save(work / "raw32.npy", capture_32(skin, rig))
    walk_skeleton.apply(rig, keys)
    rig.data.pose_position = "POSE"
    scene.render.fps = 60
    skeleton_delta = []
    poses = []
    audit = work / ("corrected" if corrected else "audit")
    audit.mkdir(exist_ok=True)
    for i in range(SAMPLES + 1):
        t = FIRST + PERIOD * (i / SAMPLES)
        scene.frame_set(int(t), subframe=t % 1.)
        # Evaluating the action also evaluates the composition curve.
        rig["Body fat percent"] = 14.
        rig.update_tag()
        bpy.context.view_layer.update()
        dg = bpy.context.evaluated_depsgraph_get()
        arm = rig.evaluated_get(dg)
        require(arm["Body fat percent"] == 14. and not any(
            not d.driver.is_valid for d in rig.animation_data.drivers), "Invalid pose evaluation")
        skeleton_delta.append(np.linalg.norm(walk_skeleton.landmarks(arm) - joints[i], axis=-1))
        poses.append(np.asarray([dual_quaternion(arm, n) for n in names], dtype="<f4"))
        obj = skin.evaluated_get(dg)
        require(np.array_equal(values(obj.data.edges, "vertices", 2, "<i4"), topology), "Deformed topology")
        xyz = surface(obj)
        if i < SAMPLES:
            xyz.tofile(audit / f"{i:03d}.bin")
        else:
            first = np.fromfile(audit / "000.bin", "<f4").reshape(-1, 3)
            require(np.linalg.norm(xyz[8:] - first[8:], axis=1).max() < .002, "Discontinuous cycle")
        if i % 10 == 0:
            print("frame", round(t, 5), "sample", i, flush=True)
    exact = np.max(skeleton_delta[:SAMPLES - walk_skeleton.OVERLAP + 1])
    print("Original skeleton peak mm", exact, "loop transition peak mm", np.max(skeleton_delta), flush=True)
    require(exact < .01, "Leg joints differ from original walk")
    if corrected:
        require(np.array_equal(np.load(work / "walk.npy"), np.stack(poses)),
                "Skin transfer changed the skeleton")
    else:
        np.save(work / "walk.npy", np.stack(poses))
        capture_arms(scene, rig, names, work)
    require(digest(path) == manifest["source_sha256"], "Source file changed")
    print("Captured", len(poses), "poses from", path, flush=True)


if __name__ == "__main__":
    extract(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), "--corrected" in sys.argv)
