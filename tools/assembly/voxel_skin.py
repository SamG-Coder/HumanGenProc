"""Local oriented voxelisation shared by private skin detail bakers."""

import numpy as np


def inside(v, f, origin, pitch, shape):
    """Oriented crossing votes in three axes, retaining the source winding.

    As in the original shell builder, two projections must agree. This keeps
    local donor openings from leaking a whole column into the result.
    """
    shape = np.asarray(shape, dtype=int)
    v = (v - origin) / pitch
    votes = np.zeros(shape, np.uint8)
    for axis in range(3):
        order = np.roll([0, 1, 2], -axis)
        grid = np.zeros(shape[order], np.int8)
        a, b, c = v[:, order][f].transpose(1, 0, 2)
        p = np.array([a, b, c])[:, :, :2]
        lo = np.ceil(p.min(0)).astype(int).clip(0, grid.shape[:2])
        end = (np.floor(p.max(0)) + 1).astype(int).clip(0, grid.shape[:2])
        spans = np.maximum(end - lo, 0)
        counts = spans.prod(1)
        ids = np.repeat(np.arange(len(counts)), counts)
        local = np.arange(len(ids)) - (counts.cumsum() - counts)[ids]
        x = lo[ids, 0] + local // spans[ids, 1]
        y = lo[ids, 1] + local % spans[ids, 1]
        u, w = b - a, c - a
        det = np.cross(u, w)[:, 2][ids]
        dx, dy = x - a[ids, 0], y - a[ids, 1]
        with np.errstate(invalid="ignore", divide="ignore"):
            s = (dx * w[ids, 1] - dy * w[ids, 0]) / det
            t = (dy * u[ids, 0] - dx * u[ids, 1]) / det
        good = (s >= 0) & (t >= 0) & (s + t <= 1) & (abs(det) > 1e-15)
        x, y, ids, s, t, det = [q[good] for q in (x, y, ids, s, t, det)]
        z = np.ceil(a[ids, 2] + s * u[ids, 2] + t * w[ids, 2]).astype(int)
        keep = (z >= 0) & (z < grid.shape[2])
        np.add.at(grid, (x[keep], y[keep], z[keep]), -np.sign(det[keep]).astype("b"))
        np.cumsum(grid, 2, out=grid)
        votes += grid.transpose(np.argsort(order)) > 0
    return votes >= 2
