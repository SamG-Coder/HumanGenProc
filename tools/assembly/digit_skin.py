"""Shared offline skin registration against the original finger and toe bones."""

import hashlib

import numpy as np
from scipy.spatial import cKDTree
import trimesh as tm

if __package__:
    from .walk_attachment import _project
else:
    from walk_attachment import _project

DONOR = "3b0045d2a95949cc64681e3adff6149e33279e6725d526a9dee5b1da68db43ec"
BINDING = "8c964368e558c8bc2425a1e60884733260e1cc805c5c190d2a1273e61aa76d12"
WALK = "6ae93dcf751817f9a09af67ccfece8de5d866d142569747a09e044684957f1ef"
GROUPS = "0ab2919ba41bfc350e32f2ec264575ab7b822d7d78f3e1ae55379d7f428e004e"


def verified(path, digest):
    if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
        raise ValueError(f"Unexpected digit reference {path.name}")
    return path


def transform(x, dq):
    """Apply the recorded dual quaternion to millimetre coordinates."""
    real, dual = dq[..., 0, :], dq[..., 1, :]
    q, d = real[..., :3], dual[..., :3]
    w = real[..., 3:4]
    norm = np.sum(real**2, axis=-1, keepdims=True)
    rotate = np.cross(q, np.cross(q, x) + w * x)
    shift = w * d - dual[..., 3:4] * q + np.cross(q, d)
    return x + 2 * (rotate + 1000 * shift) / norm


class Bones:
    """Local signed distances for relaxation, exact distances for packing."""

    def __init__(self, meshes):
        self.mesh = tm.util.concatenate(meshes)
        self.tree = cKDTree(self.mesh.triangles_center)

    def distances(self, points):
        mesh = self.mesh
        ids = self.tree.query(points, k=16)[1]
        triangles = mesh.triangles[ids].reshape(-1, 3, 3)
        nearest = tm.triangles.closest_point(triangles, np.repeat(points, 16, axis=0))
        nearest = nearest.reshape(-1, 16, 3)
        d2 = ((nearest - points[:, None, :])**2).sum(2)
        best = np.arange(len(points)), np.argmin(d2, axis=1)
        xyz, face = nearest[best], ids[best]
        bary = tm.triangles.points_to_barycentric(mesh.triangles[face], xyz)
        normal = (mesh.vertex_normals[mesh.faces[face]] * bary[:, :, None]).sum(1)
        sign = np.sign(((points - xyz) * normal).sum(1))
        signed = np.sqrt(d2[best]) * sign
        outward = (points - xyz) / np.where(abs(signed) < 1e-8, 1, signed)[:, None]
        return signed, outward

    def clearance(self, points):
        tri, centres = self.mesh.triangles, self.mesh.triangles_center
        radii = np.linalg.norm(tri - centres[:, None, :], axis=2).max(1)
        bound = cKDTree(self.mesh.vertices).query(points)[0] + 1e-8
        result = []
        for i in range(0, len(points), 256):
            x = points[i:i + 256]
            face, w = _project(x, bound[i:i + 256], tri, centres, radii, self.tree)
            nearest = (tri[face] * w[:, :, None]).sum(1)
            result.append(np.linalg.norm(x - nearest, axis=1))
        return np.concatenate(result)


def relax(points, dq, neighbours, rest, posed):
    """Support the skin in both the rest pose and the recorded joint pose."""
    inverse = np.zeros_like(dq)
    inverse[:, 0] = dq[:, 0] * [-1, -1, -1, 1]
    delta = np.zeros_like(points)
    for _ in range(6):
        d, n = posed.distances(transform(points + delta, dq))
        gap, m = rest.distances(points + delta)
        # These are mesh collision margins, not measured skin thicknesses.
        step = transform(n, inverse) * np.maximum(0, 1.9 - d)[:, None]
        step += m * np.maximum(0, 1.65 - gap)[:, None]
        for _ in range(5):
            step = .65 * (neighbours @ step) + .35 * step
        delta += step
        delta = .85 * delta + .15 * (neighbours @ delta)
    return points + delta


def covers(x, vertices, faces):
    """Point in a projected plate or nail fold using its actual triangles."""
    def cross(y, z):
        return y[..., 0] * z[..., 1] - y[..., 1] * z[..., 0]

    a, b, c = vertices[faces].transpose(1, 0, 2)
    u, v = b - a, c - a
    det = cross(u, v)
    d = x[:, None, :] - a
    with np.errstate(invalid="ignore", divide="ignore"):
        h, w = cross(d, v) / det, cross(u, d) / det
    return np.any((h >= 0) & (w >= 0) & (h + w <= 1) & (abs(det) > 1e-10), axis=1)
