"""Recover the pre-pin thigh influences from the original tissue study.

Run in system Python with NumPy and SciPy after extract_walk.py. Only restore
femoral weight that is present upstream and was lost to both pelvic groups.
No motion, joint, garment or rest-position edits are made here.
"""
from hashlib import sha256
import json
from pathlib import Path
import sys

import numpy as np
from scipy import sparse
from scipy.spatial import cKDTree

LOCAL = Path(__file__).resolve().parents[2] / ".local"
PINS = {
    "body.npz": "0d14ceafdf034271724874a7fd0c512fe4da67ef48a0664499f7ed7af3c7c164",
    "bones.json": "44a1fc29c96249b9b0c87be5a97c9fa3d385a0afed3497277ca185eed5b691fe",
    "weights.npz": "de7734e5ea6191961133337d463b157baafa6a28a8c93432f37c66ff84869079",
    "weights.npy": "9941e92c2bb2afd5ec92dcbacd5f5abfdb3a1370a9bb22a224570d1f9122113a",
}
CHANNELS = ("Femur - left", "Femur - right", "Hip bone - left", "Hip bone - right")


def diffuse(vertices, faces, weights):
    # Reproduce the connected-surface diffusion in PSN511-skin/smooth.py
    # before its world-coordinate pelvic pin. Do not diffuse across gaps.
    i, j = faces.ravel(), np.roll(faces, 1, axis=1).ravel()
    distance = np.linalg.norm(vertices[i] - vertices[j], axis=1)
    a = sparse.csr_matrix((1 / np.maximum(distance, .05)**1.5, (i, j)),
                          shape=(len(vertices), len(vertices)))
    a = sparse.diags(1 / a.sum(1).A1) @ a
    for _ in range(130):
        weights = .4 * weights + .6 * (a @ weights)
    return weights


def restore(weights, upstream):
    """Conserve total mass, nonnegative weights and all unrelated groups."""
    delta = np.maximum(0, upstream[:, :2] - weights[:, :2])
    available = weights[:, 2:].sum(1)
    scale = np.minimum(1, available / np.maximum(delta.sum(1), 1e-25))
    delta *= scale[:, None]
    result = weights.copy()
    result[:, :2] += delta
    result[:, 2:] *= np.maximum(0, 1 - delta.sum(1) / np.maximum(available, 1e-25))[:, None]
    return result


def prepare(root, work):
    if not work.resolve().is_relative_to(LOCAL.resolve()):
        raise ValueError("Use a private work directory")
    src = root / "PSN511-tissues/data"
    pins = root / "PSN511-skin/weights.npy"
    for path in (src / "body.npz", src / "bones.json", src / "weights.npz", pins):
        if sha256(path.read_bytes()).hexdigest() != PINS[path.name]:
            raise ValueError(f"Unrecognised tissue input {path.name}")
    tissue = np.load(src / "body.npz")
    names = json.loads((src / "bones.json").read_bytes())
    original = np.load(src / "weights.npz")["body"]
    v = tissue["v"]
    w = np.zeros((len(v), len(names)), "<f4")
    np.add.at(w, (np.arange(len(v))[:, None], original[:, :, 0]), original[:, :, 1] / 64.)
    columns = [names.index(n) for n in CHANNELS]
    # As in the source study, exclude any hand samples projected onto hips.
    arm = ("humerus", "ulna", "radius", "metacarp", "capitate", "hamate", "lunate",
           "pisiform", "scaphoid", "trapez", "triquetr", "finger", "hand", "thumb")
    hand = [any(s in name.lower() for s in arm) for name in names]
    ok = w[:, hand].sum(1) < .05
    w[~ok] = w[ok][cKDTree(v[ok]).query(v[~ok])[1]]
    upstream = diffuse(v, tissue["f"], w[:, columns])
    raw = np.load(work / "raw.npz")
    channels = np.load(work / "skin.npz")["names"].tolist()
    groups = np.array([channels.index(n) for n in CHANNELS])
    rig = raw["weights"][:, groups]
    # Require hip/leg dominance. Keep incidental arm influences unchanged.
    selected = np.flatnonzero((rig[:, 2:].min(1) > 0) & (rig.sum(1) > .5))
    distance, index = cKDTree(v[:, [0, 2, 1]] * [1, 1, -1]).query(raw["xyz"][selected] * 1000.)
    if (len(selected) == 0 or distance.max() > .001 or len(np.unique(index)) != len(index)
            or not np.array_equal(np.load(pins)[index][:, columns], rig[selected])):
        raise ValueError("Cannot prove correspondence between tissue and skin source")
    target = restore(rig[selected], upstream[index])
    if target.min() < 0 or not np.allclose(target.sum(1), rig[selected].sum(1), rtol=0, atol=5e-7):
        raise ValueError("Invalid thigh influence transfer")
    np.savez(work / "pre-pin.npz", ids=selected, groups=groups, target=target)
    print(len(selected), "pinned rows matched to upstream study, peak rest error mm", distance.max())


if __name__ == "__main__":
    prepare(Path(sys.argv[1]), Path(sys.argv[2]))
