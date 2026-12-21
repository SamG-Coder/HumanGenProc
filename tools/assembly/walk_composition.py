"""Extract composition-dependent movement from the original walking action.

The source rig changes a subset of its transforms with body composition.
Keep both captured endpoints and measure the interpolation fractions using
all affected rotation channels. Do not infer these fractions from body size.
"""
import bpy
import numpy as np


def _rotation_fraction(samples):
    # For normalized quaternion interpolation the coefficient ratio equals
    # the ratio of the sines of the two angles in quaternion space. Compute
    # the sines by chord length to avoid acos near identical rotations.
    q = samples[:, :, 0].astype(np.float64)
    q /= np.linalg.norm(q, axis=2, keepdims=True)

    def sine(endpoint):
        chord = np.linalg.norm(q - endpoint, axis=2)
        return chord * np.sqrt(1 - 0.25 * chord**2)

    first, last = sine(q[0]), sine(q[-1])
    if not np.all(first + last > 0):
        raise ValueError("No measurable rotation on a changed channel")
    fractions = first / (first + last)
    if np.ptp(fractions, axis=1).max() > 0.0001:
        raise ValueError("A shared rotation fraction cannot reproduce the rig")
    return np.median(fractions, axis=1).astype("<f4")


def capture_arms(scene, rig, names, work):
    """Run after extract_walk has saved the baseline clip in the private folder."""
    from extract_walk import FIRST, PERIOD, SAMPLES, dual_quaternion, require

    base = np.load(work / "walk.npy")
    require(base.shape == (SAMPLES + 1, len(names), 2, 4) and rig.data.pose_position == "POSE",
            "Expected an evaluated walk")
    require([g.name for g in scene.objects["Skin   |   Outer surface"].vertex_groups] == names,
            "Changed channel order")

    def evaluate(phase, percent):
        t = FIRST + PERIOD * (phase / SAMPLES)
        scene.frame_set(int(t), subframe=t % 1.)
        rig["Body fat percent"] = float(percent)
        rig.update_tag()
        bpy.context.view_layer.update()
        arm = rig.evaluated_get(bpy.context.evaluated_depsgraph_get())
        require(arm["Body fat percent"] == percent and
                not any(not d.driver.is_valid for d in rig.animation_data.drivers),
                "Invalid composition evaluation")
        return np.array([dual_quaternion(arm, n) for n in names], dtype="<f4")

    high = np.stack([evaluate(i, 32) for i in range(SAMPLES)])
    changed = np.abs(high - base[:-1]).max(axis=(0, 2, 3)) > 1e-6
    ids = np.flatnonzero(changed).astype("<u4")
    require(len(ids) == 60 and np.isfinite(high).all(), "Different composition-dependent channels")
    phase = 34
    samples = np.stack([evaluate(phase, p) for p in range(12, 32)] + [high[phase]])
    mix = _rotation_fraction(samples[:, ids])
    require(mix[0] == 0 and mix[-1] == 1 and np.all(np.diff(mix) >= 0), "Invalid composition order")

    def error(i, p, target):
        predicted = base[i].copy()
        predicted[ids] += mix[p - 12] * (high[i, ids] - base[i, ids])
        predicted[ids] /= np.linalg.norm(predicted[ids, 0], axis=1)[:, None, None]
        return np.abs(predicted - target).max()

    calibration = max(error(phase, p, samples[p - 12]) for p in range(12, 33))
    held_out = max(error(i, p, evaluate(i, p)) for i in (1, 24, 43, 56, 71) for p in (12, 18, 19, 25, 31))
    require(max(calibration, held_out) < 2e-6, "Captured endpoints cannot reproduce the source")
    np.save(work / "arm-ids.npy", ids)
    np.save(work / "arm-poses.npy", high[:, ids])
    np.save(work / "arm-mix.npy", mix)
    print("Changed channels", len(ids), "peak component errors", calibration, held_out, flush=True)
