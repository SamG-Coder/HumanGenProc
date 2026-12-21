"""Transfer one contact cycle of the original skeleton action to a scratch scene."""
import bpy
import numpy as np

from extract_normals import digest, require

SOURCE = "314447ad64306aa32020905d5c2b340e00c33a63c9c8373f19f76635e4e81e56"
FIRST, PERIOD = 46, 73
# The assembly film used a 19-sample crossfade between measured neighbours.
# Keep it at the loop boundary, away from the middle of the swing.
OVERLAP = 19
BONES = [f"{part} - {side}" for part in ("Hip bone", "Femur", "Patella", "Tibia", "Fibula", "Talus")
         for side in ("left", "right")]


def curves(rig):
    anim = rig.animation_data
    bag = anim.action.layers[0].strips[0].channelbag(anim.action_slot)
    channels = {f.data_path: f for f in bag.fcurves}
    require(len(channels) == len(bag.fcurves), "Ambiguous action channels")
    return channels


def landmarks(rig):
    return np.asarray([[tuple(rig.matrix_world @ p) for p in (rig.pose.bones[name].head,
                                                             rig.pose.bones[name].tail)] for name in BONES])


def capture(path, work):
    require(digest(path) == SOURCE, "Wrong walking skeleton")
    bpy.ops.wm.open_mainfile(filepath=str(path), use_scripts=False)
    scene = bpy.context.scene
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    require(rig.data.pose_position == "POSE" and scene.render.fps == 60 and scene.render.fps_base == 1
            and (scene.frame_start, scene.frame_end) == (1, 211), "Unexpected skeleton timing")
    contacts = [m.frame for m in scene.timeline_markers if m.name.startswith("L contact")]
    require(sorted(contacts) == [46, 119, 192], "Unexpected contact times")
    points = []
    for t in range(FIRST, FIRST + PERIOD + 1):
        scene.frame_set(t)
        points.append(landmarks(rig.evaluated_get(bpy.context.evaluated_depsgraph_get())))
    np.save(work / "source-joints.npy", points)
    # Read original control properties, never infer rotations from joint centres.
    samples = np.arange(FIRST, FIRST + PERIOD + 1)
    alpha = np.clip((samples - (FIRST + PERIOD - OVERLAP)) / OVERLAP, 0., 1.)
    alpha = alpha**2 * (3 - 2 * alpha)
    keys = {}
    for name, curve in curves(rig).items():
        current = np.array([curve.evaluate(int(t)) for t in samples])
        previous = np.array([curve.evaluate(int(t - PERIOD)) for t in samples])
        keys[name] = (current + alpha * (previous - current)).astype("<f4")
    require(len(keys) == 165 and digest(path) == SOURCE, "Changed walking action")
    return keys, np.asarray(points)


def apply(rig, keys):
    target = curves(rig)
    require(set(target) - {'["Body fat percent"]'} == set(keys), "Incompatible actions")
    for name, samples in keys.items():
        curve = target[name]
        points = curve.keyframe_points
        points.clear()
        points.add(len(samples))
        coords = np.column_stack((FIRST + np.arange(len(samples)), samples))
        points.foreach_set("co", coords.astype("<f4").ravel())
        for point in points:
            point.interpolation = "LINEAR"
        curve.update()
    rig.animation_data.action.update_tag()
    rig.update_tag()
