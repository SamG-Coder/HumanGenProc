"""Fit the tissue recovery against the uncut thigh surface throughout the walk.

Run in BlenderCLI. All coordinates below are in renderer axes, in millimetres.
Only the original skeleton and rest surfaces enter this check.
"""
from pathlib import Path
import sys

from mathutils.bvhtree import BVHTree
from mathutils.kdtree import KDTree
import numpy as np

LOCAL = Path(__file__).resolve().parents[2] / ".local"


def transform(x, dq):
    real, dual = dq[..., 0, :], dq[..., 1, :]
    q, d = real[..., :3], dual[..., :3]
    w = real[..., 3:4]
    norm = np.sum(real**2, axis=-1, keepdims=True)
    rotate = np.cross(q, np.cross(q, x) + w * x)
    shift = w * d - dual[..., 3:4] * q + np.cross(q, d)
    return x + 2 * (rotate + 1000 * shift) / norm


def contacts(xyz, polygons):
    tree = BVHTree.FromPolygons(xyz.tolist(), polygons, all_triangles=True)
    hits = set()
    for a, b in tree.overlap(tree):
        if a < b and set(polygons[a]).isdisjoint(polygons[b]):
            hits.update(polygons[a])
            hits.update(polygons[b])
    return hits


def contact_distance(x, hits):
    tree = KDTree(len(hits))
    for i in sorted(hits):
        tree.insert(x[i].tolist(), i)
    tree.balance()
    return np.asarray([tree.find(v)[-1] for v in x.tolist()])


class Sweep:
    def __init__(self, work):
        raw = np.load(work / "raw.npz")
        data = np.load(work / "pre-pin.npz")
        self.ids, self.groups, self.target = data["ids"], data["groups"], data["target"]
        w = raw["weights"]
        self.base = w[self.ids[:, None], self.groups]
        self.x = raw["xyz"].astype(float) * 1000.
        self.end = np.load(work / "raw32.npy") * 1000.
        self.poses = np.load(work / "walk.npy")[:-1].astype(float)
        # Include the entire hip and upper leg on each side, extending beyond
        # the vertices under test. A nearby hand is a separate component.
        trunk = w[:, self.groups].sum(1) > .45
        faces = raw["triangles"]
        region = faces[trunk[faces].all(1)]
        self.vertices, mapping = np.unique(region, return_inverse=True)
        self.polygons = mapping.reshape(-1, 3).tolist()
        self.rows = np.searchsorted(self.vertices, self.ids)
        if not np.array_equal(self.vertices[self.rows], self.ids):
            raise ValueError("A recovered vertex is outside the contact test")
        self.w = w[self.vertices].astype(float)
        self.active = self.w.max(0) > 0
        self.bones = self.poses[:, self.active].reshape(len(self.poses), -1, 8)

    def measure(self, rows, surfaces):
        self.w[self.rows[:, None], self.groups] = rows
        bindings = self.w[:, self.active]
        hits = set()
        for frame in self.bones:
            dq = (bindings @ frame).reshape(-1, 2, 4)
            for surface in surfaces:
                posed = transform(surface[self.vertices], dq)
                hits.update(contacts(posed, self.polygons))
        return set(self.vertices[list(hits)]) if hits else set()


def fit(work):
    if not work.resolve().is_relative_to(LOCAL.resolve()):
        raise ValueError("Use a private work directory")
    model = Sweep(work)
    ends = [model.x, model.end]
    hits = model.measure(model.target, ends)
    if not hits:
        raise ValueError("Expected contact in the unconstrained transfer")
    print("Colliding points before contact solve", len(hits), flush=True)
    distance = contact_distance(model.x, hits)[model.ids]
    joints = np.load(work / "source-joints.npy")
    # Scale a smooth transition by the source's inter-hip distance. Search
    # narrowest first to preserve movement outside the actual contact sites.
    spacing = np.median(np.linalg.norm(joints[:, 2, 0] - joints[:, 3, 0], axis=1))
    for width in spacing * np.arange(1, 9) / 8:
        alpha = -np.expm1(-.5 * (distance / width)**2)
        rows = (model.base + alpha[:, None] * (model.target - model.base)).astype("<f4")
        hits = model.measure(rows, ends)
        print("Width mm", round(width, 3), "intersecting vertices", len(hits), flush=True)
        if not hits:
            break
    else:
        raise ValueError("No contact-free transfer for the source walk")
    changed = np.any(rows != model.base, axis=1)
    np.savez(work / "thigh.npz", ids=model.ids[changed], groups=model.groups,
             original=model.base[changed], corrected=rows[changed])
    print("Recovered rows", changed.sum(), "tested triangles", len(model.polygons), flush=True)


if __name__ == "__main__":
    fit(Path(sys.argv[1]))
