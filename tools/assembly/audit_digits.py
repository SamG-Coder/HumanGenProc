"""Check private T09 hand and foot bindings against all recorded Blender walk samples.

From the repository root, run
    blender.exe tools/assembly/audit_digits.py hands .local/hands-qa/registered.npz
    blender.exe tools/assembly/audit_digits.py feet .local/feet-qa/registered.npz
Optional trailing arguments select percentages, e.g. 12 22 32. With none
specified, the audit visits the complete reference set from 12 through 32.
This checks captured shape states and the recorded rig, before optional
procedural controls such as stature. No study data is written.
"""
import argparse
import hashlib
import json
from pathlib import Path
import sys

from mathutils.bvhtree import BVHTree
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from pack_detail import WEIGHT_MAX, check_triangles, quantize, reference
from walk_contacts import transform

LOCAL = HERE.parents[1] / ".local"
WALK = LOCAL / "skeleton-original"


def _read(stream, entry):
    stream.seek(entry["offset"])
    p = np.fromfile(stream, "<f4", 3 * entry["vertices"]).reshape(-1, 3)
    f = np.fromfile(stream, "<u4", 3 * entry["triangles"]).reshape(-1, 3)
    return p[:, [0, 2, 1]] * [1, 1, -1], f


def _shape(pct, rows, baseline):
    if pct == 12:
        return baseline
    fat = LOCAL / "fat"
    state = json.loads((fat / "index.json").read_bytes())["states"][str(pct)]
    data = (fat / f"{pct}.bin").read_bytes()
    if hashlib.sha256(data).hexdigest() != state["sha256"] or state["meshes"][-1] != 1652:
        raise ValueError("Unexpected reference composition")
    offset = sum(rows[i]["vertices"] for i in state["meshes"][:-1]) * 12
    return np.frombuffer(data, "<f4", count=baseline.size, offset=offset).reshape(baseline.shape)


def _poses(pct):
    frames = np.load(WALK / "walk.npy")[:-1].astype(float)
    indices = np.load(WALK / "arm-ids.npy")
    amount = np.load(WALK / "arm-mix.npy")[pct - 12]
    frames[:, indices] += amount * (np.load(WALK / "arm-poses.npy") - frames[:, indices])
    frames /= np.linalg.norm(frames[:, :, 0], axis=2)[:, :, None, None]
    return frames


def _check(label, points, faces, pose, bones):
    skin = BVHTree.FromPolygons(points.tolist(), faces, all_triangles=True)
    for a, b in skin.overlap(skin):
        if a < b and set(faces[a]).isdisjoint(faces[b]):
            raise ValueError(f"{label} skin triangles {a} and {b} intersect")
    for name, group, xyz, poly in bones:
        v = xyz if pose is None else transform(xyz, pose[group])
        bone = BVHTree.FromPolygons(v.tolist(), poly, all_triangles=True)
        if skin.overlap(bone):
            raise ValueError(f"{label} intersects {name}")


def audit(region, patch, percentages):
    phalanx, meta = (("hand phalanx", "Metacarpal") if region == "hands"
                     else ("foot phalanx", "Metatarsal"))
    assembly = LOCAL / "assembly"
    baseline = reference(assembly)
    rows = json.loads((assembly / "manifest.json").read_bytes())["meshes"]
    with np.load(WALK / "skin.npz") as source:
        names = source["names"].tolist()
    bones = []
    with (assembly / "data.bin").open("rb") as stream:
        _, original = _read(stream, rows[1652])
        for row in rows:
            name = row["name"]
            if name in names and (phalanx in name or meta in name):
                v, f = _read(stream, row)
                bones.append((name, names.index(name), v, f.tolist()))
    if len(bones) != 38:
        raise ValueError(f"Missing bones for {region}")
    tri, removed = patch["triangles"], patch["remove"]
    if not ((patch["points"][:, 1] < .22) == (region == "feet")).all():
        raise ValueError(f"Expected a {region} patch")
    check_triangles(tri, original, removed)
    # Include the first ring of uncut T09 faces around each attachment.
    retained = np.delete(original, removed, axis=0)
    rim = tri[tri < len(baseline)]
    collar = retained[np.isin(retained, rim).any(axis=1)]
    ids, local = np.unique(np.vstack([tri, collar]), return_inverse=True)
    faces = local.reshape(-1, 3).tolist()
    old = ids[ids < len(baseline)]
    anchors = patch["anchors"]
    weight = (quantize(patch["weights"]).astype("f4") / WEIGHT_MAX)[:, :, None]
    delta = patch["points"] - np.sum(baseline[anchors] * weight, axis=1)
    used, inverse = np.unique(np.r_[old, anchors.ravel()], return_inverse=True)
    bindings = np.load(WALK / "bound.npy", mmap_mode="r")[used].astype(float)
    active = bindings.max(0) > 0
    n = len(old)
    # Measure the signed area relative to the undeformed patch with the
    # local rigid rotation removed. Test the seam as well as the fingers/toes.
    base = np.vstack([baseline[old], patch["points"]]).astype(float) * 1000.
    face = local.reshape(-1, 3)[:len(tri)]

    def normals(v):
        a, b, c = v[face].transpose(1, 0, 2)
        return np.cross(b - a, c - a)

    initial = normals(base)
    magnitude = np.sum(initial * initial, axis=1)

    def area_ratio(v, dq=None):
        rotated = initial
        if dq is not None:
            rotation = np.zeros_like(dq)
            rotation[:, 0, :] = dq[:, 0, :]
            rotated = transform(initial, rotation[face[:, 0]])
        ratio = np.sum(normals(v) * rotated, axis=1) / magnitude
        if not np.isfinite(ratio).all() or ratio.min() <= 0:
            raise ValueError(f"Reversed {region} triangle {ratio.argmin()}")
        return ratio.min()

    for pct in percentages:
        shape = _shape(pct, rows, baseline)
        detail = delta + np.sum(shape[anchors] * weight, axis=1)
        rest = np.vstack([shape[old], detail]).astype(float) * 1000
        _check(f"{pct}% rest", rest, faces, None, bones)
        minimum = area_ratio(rest)
        poses = _poses(pct)
        for frame, pose in enumerate(poses, 1):
            dq = (bindings[:, active] @ pose[active].reshape(-1, 8)).reshape(-1, 2, 4)
            dq /= np.linalg.norm(dq[:, 0], axis=1)[:, None, None]
            rows_dq = dq[inverse]
            refined = (rows_dq[n:].reshape(-1, 3, 2, 4) * weight[..., None]).sum(1)
            attachment = np.vstack([rows_dq[:n], refined])
            points = transform(rest, attachment)
            minimum = min(minimum, area_ratio(points, attachment))
            _check(f"{pct}% frame {frame}", points, faces, pose, bones)
        print(f"{pct}% passed rest and {len(poses)} poses against {len(bones)} bones",
              f"for {region}, minimum area ratio {minimum:.4f}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("region", choices=("hands", "feet"))
    parser.add_argument("patch", type=Path)
    parser.add_argument("percentages", type=int, nargs="*", choices=range(12, 33))
    args = parser.parse_args()
    with np.load(args.patch) as data:
        audit(args.region, data, args.percentages or range(12, 33))
