"""Register the study's separate nail surfaces against its pre-voxel skin.

Only the private, offline geometry generator imports this module. No plate
or skin vertices from the study are embedded in this source. The skin
correspondence comes from exactly reproducing the original subdivision,
then testing all triangle indices against the registered donor.
"""

from functools import lru_cache
import hashlib
import json
from pathlib import Path

import numpy as np
from scipy.interpolate import RBFInterpolator
import trimesh

# The comparative source predates the assembly hash. Pin its separate surfaces
# and inventory too: changing only the plates need not change the skin topology.
SOURCE = {
    "meta.json": "5ae06d8adabc480bd88ea742ff8911f6758b93dcead2e152eafc75f9b0cf0e35",
    "raw.npz": "b7b5f0096c450c20f77639f8fd751b61689092c86d491990be8d86ac26cee8dd",
    "curves.json": "daf85ca81f21e14abed7b5be274b30f2ed973c0e2dba8a089205364a35f6faf2",
    "curves.npz": "ca101ce7bf0aa495bd7615ce026f473444627b2e45213e1fdd7c80ada904e810",
}


@lru_cache(maxsize=1)
def _registered_skin(data):
    for file, expected in SOURCE.items():
        digest = hashlib.sha256()
        with (data / file).open("rb") as stream:
            for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                digest.update(chunk)
        if digest.hexdigest() != expected:
            raise ValueError(f"Unexpected comparative source {file}")
    records = json.loads((data / "meta.json").read_bytes())
    records.update(json.loads((data / "curves.json").read_bytes()))
    vertices = []
    faces = []
    count = 0
    with np.load(data / "raw.npz") as raw, np.load(data / "curves.npz") as curves:
        for name, (region, key, n, low, high, materials) in records.items():
            if region != 9 or not any(m.startswith("Skin") for m in materials):
                continue
            if (name.endswith((".g", ".j")) or n < 4 or not np.isfinite(high).all()
                    or max(high) < 1 or min(low) < -410):
                continue
            source = curves if key.startswith("c") else raw
            points = source["v" + key]
            vertices.append(points)
            faces.append(source["f" + key] + count)
            count += len(points)
    skin = trimesh.Trimesh(np.round(np.vstack(vertices), 2), np.vstack(faces))
    skin.update_faces(skin.unique_faces() & skin.nondegenerate_faces())
    skin.remove_unreferenced_vertices()
    source, topology = trimesh.remesh.subdivide(skin.vertices, skin.faces)
    with np.load(data / "skinbase.npz") as donor:
        registered = donor["v"]
        if source.shape != registered.shape or not np.array_equal(topology, donor["f"]):
            raise ValueError("Unverified subdivision in nail registration")
    # Interpolate the *displacement*, retaining the original separate nail
    # geometry. A small regularizer handles coincident points at source seams.
    displacement = RBFInterpolator(
        source, registered - source, neighbors=24, kernel="linear", smoothing=0.01
    )
    return records, displacement


def nail_meshes(study, side, foot=True, fold=False):
    """Return five (points, faces) pairs, digit 1 to 5, in Blender mm."""
    if side not in (1, -1):
        raise ValueError("Expected left (+1) or right (-1) side")
    data = Path(study) / "PSN511-tissues" / "data"
    records, displacement = _registered_skin(data)
    name = "Perionyx" if fold else "Nail plate"
    name += " (foot)" if foot else ""
    name += ".l" if side == 1 else ".r"
    key = records[name][1]
    with np.load(data / "raw.npz") as raw:
        points = raw["v" + key].astype(float)
        mesh = trimesh.Trimesh(points + displacement(points), raw["f" + key])
    parts = mesh.split(only_watertight=False, repair=False)
    if len(parts) != 5:
        raise ValueError(f"Expected five components in {name}")
    # Digit one is medial on the foot and lateral in the hand's bind pose.
    parts = sorted(parts, key=lambda p: side * p.centroid[0], reverse=not foot)
    return [(np.asarray(p.vertices), np.asarray(p.faces)) for p in parts]


def nail_skins(study, side, foot=True, fold=False):
    return [v for v, _ in nail_meshes(study, side, foot, fold)]
