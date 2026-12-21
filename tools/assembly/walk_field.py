"""Build the optional internal motion lookup from the pinned rest assembly.

Every entry indexes a real Blender group. The renderer interpolates the
corresponding dual quaternions. This spatial transfer is approximate and
does not replace the recorded per-vertex bindings on the skin.
"""
import hashlib
import json
from pathlib import Path

import numpy as np
from scipy.ndimage import maximum_filter
from scipy.spatial import cKDTree

# Renderer coordinates in millimetres, x fastest in storage.
ORIGIN = np.array([-400, -60, -280])
STEP = 10
SHAPE = (57, 187, 81)
MANIFEST = "2dd71cced6cf3a290a1811c14e5ecb59987b24a6699c2244ec39f8f57289c573"


def _reference(local, names):
    base = local / "assembly"
    raw = (base / "manifest.json").read_bytes()
    if hashlib.sha256(raw).hexdigest() != MANIFEST:
        raise ValueError("Expected the pinned Blender assembly")
    manifest = json.loads(raw)
    bones = {name: i for i, name in enumerate(names)}
    if len(names) != 180 or len(bones) != 180:
        raise ValueError("Unexpected Blender skin group inventory")
    points, labels = [], []
    occupied = np.zeros(SHAPE, dtype=bool)
    with (base / "data.bin").open("rb") as stream:
        content = hashlib.sha256()
        for block in iter(lambda: stream.read(1 << 20), b""):
            content.update(block)
        if content.hexdigest() != manifest["data_sha256"]:
            raise ValueError("Corrupt assembly geometry")
        for row in manifest["meshes"]:
            stream.seek(row["offset"])
            xyz = np.fromfile(stream, "<f4", count=3 * row["vertices"]).reshape(-1, 3)
            xyz = xyz[:, [0, 2, 1]] * [1., 1., -1.]
            cell = np.rint((xyz - ORIGIN) / STEP).astype(np.int32)
            if cell.min() < 0 or np.any(cell.max(0) >= SHAPE[::-1]):
                raise ValueError("Reference vertex outside the recorded field")
            occupied[tuple(cell[:, ::-1].T)] = True
            if row["name"] in bones:
                points.append(xyz)
                labels.append(np.full(len(xyz), bones[row["name"]], dtype=np.uint8))
    if len(points) != len(bones) or len({int(g[0]) for g in labels}) != len(bones):
        raise ValueError("Each recorded group needs one matching bone mesh")
    groups = np.concatenate(labels)
    # Include every corner of every cell touched by the reference vertices.
    return np.vstack(points), groups, maximum_filter(occupied, size=3).ravel()


def field(local: Path, names: np.ndarray, work: Path | None = None) -> np.ndarray:
    """Return Z, Y, X in the same source group order as the walk palette."""
    bones, ids, active = _reference(local, names)
    nodes = np.indices(SHAPE).reshape(3, -1)[::-1].T * STEP + ORIGIN
    with np.load((work or local / "skeleton-original") / "skin.npz") as source:
        if not np.array_equal(names, source["names"]):
            raise ValueError("Skin and animation group order differ")
        # The first eight points are the unweighted protection helper.
        skin = source["xyz"][8:].astype(np.float64) * 1000
        weights = np.load((work or local / "skeleton-original") / "bound.npy")[8:]
    if (skin.shape != (134701, 3) or weights.shape != (len(skin), len(names)) or
            weights.min() < 0 or not np.allclose(weights.sum(1), 1)):
        raise ValueError("Incomplete source skin binding")
    distance, nearest = cKDTree(skin).query(nodes, workers=8)
    result = weights.argmax(axis=1).astype(np.uint8)[nearest]
    # A rigid bone can contribute to any corner within a cell diagonal.
    # Beyond that support, use the closest original sample. The unoccupied
    # exterior extends the skin groups so a nearby limb's bones do not
    # capture the outer surface of the torso.
    d, vertex = cKDTree(bones).query(nodes[active], workers=8)
    use_bone = (d <= STEP * np.sqrt(3)) | (d < distance[active])
    result[active] = np.where(use_bone, ids[vertex], result[active])
    return result.reshape(SHAPE)
