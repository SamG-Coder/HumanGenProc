"""Transfer the recovered T09 bone weights to the existing renderer's garment.

Run cargo test --locked --release -p human-body-render capture_walk_attachment
-- --ignored to write cloth.bin and cloth32.bin in .local/walk-attachment.
Only capture_32 runs in Blender. The offline transfer uses NumPy and SciPy.
"""
import hashlib
from pathlib import Path

import numpy as np

POSITIONS = {
    12: "4ac1ced60b8c251f41b6bdde6404101b9e3dae5ed710df4e88c887f931bb5479",
    32: "3d1b70c4dc06bacb350dd3bc5d2c395ccdff61f9495dc45caa06f3c54d2443ef",
}


def capture_32(skin, rig):
    """Read the other end of the Blender shape stack with coverage intact."""
    import bpy
    from extract_normals import require, values, world

    prop = "Body fat percent"
    require(rig.data.pose_position == "REST" and rig[prop] == 12., "Wrong rest state")
    matrix = np.asarray(skin.matrix_world, dtype="<f4")
    keys = skin.data.shape_keys

    def positions(key):
        return world(values(key.data, "co", 3), matrix)

    try:
        rig[prop] = 32.
        rig.update_tag()
        bpy.context.view_layer.update()
        xyz = positions(keys.reference_key)
        increments = [key for key in keys.key_blocks if key != keys.reference_key]
        require(len(increments) == 20 and all(key.value == 1 for key in increments),
                "Unexpected 32% shape stack")
        for key in increments:
            xyz += positions(key) - positions(key.relative_key)
        return xyz[:, [0, 2, 1]] * [1, 1, -1] * 0.001
    finally:
        rig[prop] = 12.
        rig.update_tag()
        bpy.context.view_layer.update()


def read_cloth(path, percent=12):
    """The first three of the renderer's six packed words hold positions in metres."""
    words = np.fromfile(Path(path), dtype="<u4").reshape(12484, 6)
    xyz = words[:, :3].copy().view("<f4")
    if (not np.all(words[:, 4] >> 24 == 10) or
            hashlib.sha256(xyz.tobytes()).hexdigest() != POSITIONS.get(percent)):
        raise ValueError("Expected the unchanged rest garment in renderer order")
    return xyz


def _dot(a, b):
    return np.einsum("...i,...i->...", a, b)


def _body(xyz, faces, cloth):
    """Separate the hanging arms from the torso and legs by edge connectivity."""
    from scipy.sparse import coo_matrix
    from scipy.sparse.csgraph import connected_components
    from scipy.spatial import cKDTree

    distance, nearest = cKDTree(xyz).query(cloth)
    # A triangle nearer than a known vertex must intersect the corresponding
    # sphere. Keep an extra edge length so the entire triangle is present.
    edges = xyz[faces] - xyz[faces[:, [1, 2, 0]]]
    extent = np.sqrt(_dot(edges, edges).max())
    low = (cloth[:, 1] - distance).min() - extent
    high = (cloth[:, 1] + distance).max() + extent
    mask = (low <= xyz[:, 1]) & (xyz[:, 1] <= high)
    faces = faces[mask[faces].all(axis=1)]
    a, b = faces.ravel(), faces[:, [1, 2, 0]].ravel()
    graph = coo_matrix((np.ones(len(a)), (a, b)), shape=(len(xyz), len(xyz)))
    _, labels = connected_components(graph, directed=False)
    torso = np.bincount(labels).argmax()
    # On larger compositions a hanging hand can be the nearest vertex.
    # Only use the connected trunk component for the final search.
    outside = labels[nearest] != torso
    if outside.any():
        distance[outside] = cKDTree(xyz[labels == torso]).query(cloth[outside])[0]
        if (cloth[:, 1] - distance).min() < low + extent - 1e-12 or (
                cloth[:, 1] + distance).max() > high - extent + 1e-12:
            raise ValueError("A closest torso face may extend beyond the search bounds")
    return faces[labels[faces[:, 0]] == torso], distance


def _closest(points, triangles):
    """Closest point on each paired triangle, including its edges and corners."""
    a, b, c = triangles.transpose(1, 0, 2)
    u, v, w = b - a, c - a, points - a
    n = np.cross(u, v)
    scale = _dot(n, n)
    with np.errstate(invalid="ignore", divide="ignore"):
        s = _dot(np.cross(w, v), n) / scale
        t = _dot(np.cross(u, w), n) / scale
    inside = (s >= 0) & (t >= 0) & (s + t <= 1)
    bary = np.column_stack((1 - (s + t), s, t))
    best = np.full(len(points), np.inf)
    best[inside] = _dot(w[inside], n[inside]) ** 2 / scale[inside]
    for i, j in [(0, 1), (1, 2), (2, 0)]:
        d = triangles[:, j] - triangles[:, i]
        r = points - triangles[:, i]
        length2 = _dot(d, d)
        f = np.divide(_dot(d, r), length2, out=np.zeros_like(length2), where=length2 > 0)
        f = f.clip(0, 1)
        residual = r - f[:, None] * d
        dist = _dot(residual, residual)
        keep = dist < best
        best[keep] = dist[keep]
        bary[keep] = 0
        bary[keep, i] = 1 - f[keep]
        bary[keep, j] = f[keep]
    return best, bary


def _project(points, bound, triangles, centres, radii, tree):
    # A fixed number of nearest centroids can miss a large or thin triangle.
    # Search bounding spheres first, then compare exact point/triangle distances.
    lists = tree.query_ball_point(points, bound + radii.max(), return_sorted=True)
    row = np.repeat(np.arange(len(points)), [len(ids) for ids in lists])
    col = np.concatenate(lists).astype(np.intp)
    gap = points[row] - centres[col]
    keep = _dot(gap, gap) <= (bound[row] + radii[col]) ** 2
    row, col = row[keep], col[keep]
    distance, bary = _closest(points[row], triangles[col])
    # Break ties in source order, including coincident cap vertices.
    order = np.lexsort((col, distance, row))
    first = order[np.r_[True, np.diff(row[order]) != 0]]
    if len(first) != len(points) or np.any(distance[first] > bound ** 2):
        raise ValueError("Incomplete closest-surface search")
    return col[first], bary[first]


def transfer(xyz, triangles, weights, cloth):
    """Interpolate the unmodified rest skin's groups at every cloth vertex."""
    from scipy.spatial import cKDTree

    xyz, cloth = np.asarray(xyz, dtype=np.float64), np.asarray(cloth, dtype=np.float64)
    if (xyz.shape != (144958, 3) or triangles.shape != (289844, 3) or
            weights.shape != (len(xyz), 180) or cloth.shape != (12484, 3) or
            triangles.min() < 0 or triangles.max() >= len(xyz)):
        raise ValueError("Expected the original uncut T09 skin and the fitted garment")
    faces, bound = _body(xyz, triangles, cloth)
    vertices = xyz[faces]
    centres = vertices.mean(axis=1)
    offsets = vertices - centres[:, None, :]
    radii = np.sqrt(_dot(offsets, offsets).max(axis=1))
    tree = cKDTree(centres)
    output = np.empty((len(cloth), weights.shape[1]), dtype="<f4")
    gap = np.empty(len(cloth), dtype="<f4")
    for start in range(0, len(cloth), 512):
        rows = slice(start, start + 512)
        # Floating-point slack for a winning triangle touching the bounding sphere.
        ids, bary = _project(cloth[rows], bound[rows] + 1e-12, vertices, centres, radii, tree)
        output[rows] = np.einsum("ij,ijk->ik", bary, weights[faces[ids]])
        contact = np.einsum("ij,ijk->ik", bary, vertices[ids])
        delta = cloth[rows] - contact
        a, b, c = vertices[ids].transpose(1, 0, 2)
        gap[rows] = np.where(_dot(delta, np.cross(b - a, c - a)) > 0, np.linalg.norm(delta, axis=1), 0)
    if output.min() < 0 or not np.allclose(output.sum(axis=1), 1, atol=1e-6, rtol=0):
        raise ValueError("Invalid source influences")
    return output, gap
