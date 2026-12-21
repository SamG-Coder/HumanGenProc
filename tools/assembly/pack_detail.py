r"""Pack private T09 replacements for the Studio. All coordinates are in metres.

Example
    python tools/assembly/pack_detail.py --rest .local/assembly \
        --output .local/detail.bin .local/mouth-source/patch.npz \
        .local/hands-qa/registered.npz .local/feet-qa/registered.npz

Each patch supplies original triangle IDs in remove, absolute replacement points,
their source vertex IDs in anchors and replacement triangles. In each input file
the first new vertex is 134709. Optional classes are 0 for skin, 1/2 for upper
and lower lips, 3/4 for their lining, 7 for nail plates and 8 for the
perionyx. Classes 5/6 are reserved for teeth.
A single anchor ID per point or three IDs and matching weights can be supplied.
Optional clearance is the distance to the nearest bone in metres, or zero
where the source has no nearby bone measurement. On the fingers and toes
the packed value also limits the inward thickness near opposing skin.
"""

import argparse
import hashlib
from itertools import product
import json
from pathlib import Path
import struct
import zipfile

import numpy as np

if __package__:
    from .check_pack import verify
else:
    from check_pack import verify


VERTICES = 134_709
FACES = 268_845
MAX_BYTES = 8 * 1024**2
HEADER = struct.Struct("<4sIII")
POINT = np.dtype([("delta", "<f4", (3,)), ("class", "<u4"), ("binding", "<u4", (3,))])
WEIGHT_MAX = (1 << 14) - 1
MAX_POINTS = 1 << 18


def require(ok, message):
    if not ok:
        raise ValueError(message)


def checked(array, name, dtype, shape):
    require(array.dtype.newbyteorder("=") == np.dtype(dtype), f"{name} must have dtype {dtype}")
    require(array.ndim == len(shape) and all(n is None or n == m for n, m in zip(shape, array.shape)),
            f"Invalid {name} shape {array.shape}")
    return array.astype(dtype, copy=False)


def reference(path):
    """Read pinned Blender mm in assembly order, or a preconverted T09 .npy."""
    if path.is_dir():
        verify(path)
        mesh = json.loads((path / "manifest.json").read_bytes())["meshes"][1652]
        require(mesh["layer"].startswith("T09 ") and mesh["vertices"] == VERTICES
                and mesh["triangles"] == FACES, "Unexpected T09 inventory")
        with (path / "data.bin").open("rb") as stream:
            stream.seek(mesh["offset"])
            xyz = np.fromfile(stream, "<f4", 3 * VERTICES).reshape(-1, 3)
        rest = xyz[:, [0, 2, 1]] / np.array([1000, 1000, -1000], dtype="<f4")
    else:
        require(path.suffix == ".npy", "Expected a rest .npy or an assembly directory")
        rest = np.load(path, allow_pickle=False, mmap_mode="r")
        checked(rest, "rest", "float32", (VERTICES, 3))
    require(np.isfinite(rest).all() and (np.abs(rest) <= 5).all(),
            "Expected finite rest positions in engine metres")
    return rest


def quantize(weights):
    """Round a convex triple to 14 bits, retaining an exact partition of unity."""
    total = weights.sum(axis=1, dtype="float64", keepdims=True)
    require(np.isfinite(weights).all() and (weights >= 0).all() and
            (np.abs(total - 1) <= 1e-5).all(), "Invalid anchor weights")
    scaled = weights / total * WEIGHT_MAX
    whole = scaled.astype("uint32")
    # Each row has at most two unallocated units. Resolve ties in input order.
    rank = np.argsort(whole - scaled, axis=1, kind="stable")
    missing = WEIGHT_MAX - whole.sum(axis=1)
    for k in range(2):
        rows = np.flatnonzero(missing > k)
        whole[rows, rank[rows, k]] += 1
    require((whole.sum(axis=1) == WEIGHT_MAX).all(), "Could not quantize anchor weights")
    return whole


def in_region(points, classes):
    """Mirror the renderer's attachment regions at rest, before composition edits."""
    x, y, z = points.T
    x = np.abs(x)
    foot = (-0.10 < y) & (y < 0.22) & (x < 0.32) & (np.abs(z) < 0.38)
    hand = (0.50 <= y) & (y < 1.05) & (0.14 <= x) & (x < 0.45) & (np.abs(z) < 0.28)
    mouth = (1.46 <= y) & (y < 1.59) & (x < 0.09) & (0.025 <= z) & (z < 0.18)
    return ((foot | hand) & ((classes == 0) | (classes >= 7))) | (mouth & (classes <= 4))


def thickness_limit(rest, points, faces, clearance):
    """Bound measured T02 insets on opposite sides of a thin finger or toe.

    For each skin point p, grow a ball tangent at p along its inward normal
    until it meets another skin sample q. The radius is |p-q|² / (2 n·(p-q))
    for the outward unit normal n. Keep a margin for triangle interiors and
    changes in body composition. This changes neither skin nor motion data.
    """
    active = np.flatnonzero((points[:, 1] < 1.46) & (clearance > 0))
    if not len(active):
        return clearance
    vertices = np.vstack((rest, points)).astype("float64")
    a, b, c = vertices[faces].transpose(1, 0, 2)
    areas = np.cross(b - a, c - a)
    normals = np.zeros_like(vertices)
    for ids in faces.T:
        np.add.at(normals, ids, areas)
    normals = normals[VERTICES:]
    length = np.linalg.norm(normals, axis=1, keepdims=True)
    np.divide(normals, length, out=normals, where=length > 0)
    # A 12 mm neighbourhood spans the largest measured T02 inset. Limit
    # only local folds, preserving the donor on broad palm and foot surfaces.
    reach = 0.012
    xyz = vertices[VERTICES:]
    cells = {}
    for i, cell in zip(active, np.floor(xyz[active] / reach).astype(int)):
        cells.setdefault(tuple(cell), []).append(i)
    limit = clearance.copy()
    for (x, y, z), ids in cells.items():
        nearby = [i for a, b, c in product((-1, 0, 1), repeat=3)
                  for i in cells.get((x + a, y + b, z + c), ())]
        # Bound temporary memory independently of the local point density.
        chunk = max(1, 262144 // len(nearby))
        neighbours = xyz[nearby]
        for start in range(0, len(ids), chunk):
            rows = ids[start:start + chunk]
            delta = xyz[rows, None] - neighbours
            squared = np.einsum("ijk,ijk->ij", delta, delta)
            projection = np.einsum("ijk,ik->ij", delta, normals[rows])
            radius = np.full_like(squared, np.inf)
            np.divide(squared, 2 * projection, out=radius,
                      where=(projection > 0) & (squared <= reach * reach))
            limit[rows] = np.minimum(limit[rows], 0.70 * radius.min(axis=1))
    return limit


def read_patch(path, rest, base, available):
    # Reject oversized archives before inflating individual arrays. Three
    # source bindings, class and clearance use 41 input bytes per 28-byte record.
    with zipfile.ZipFile(path) as archive:
        members = archive.namelist()
        fields = {"remove.npy", "anchors.npy", "points.npy", "triangles.npy"}
        optional = {"classes.npy", "weights.npy", "clearance.npy"}
        require(len(set(members)) == len(members) and fields <= set(members) <= fields | optional,
                "Invalid patch fields")
        require(sum(z.file_size for z in archive.infolist()) <= MAX_BYTES * 41 // POINT.itemsize + 8192,
                "Patch archive exceeds size limit")
    with np.load(path, allow_pickle=False) as data:
        remove = checked(data["remove"], "remove", "uint32", (None,))
        points = checked(data["points"], "points", "float32", (None, 3))
        if "weights" in data:
            anchors = checked(data["anchors"], "anchors", "uint32", (len(points), 3))
            weights = checked(data["weights"], "weights", "float32", (len(points), 3))
        else:
            single = checked(data["anchors"], "anchors", "uint32", (len(points),))
            anchors = np.repeat(single[:, None], 3, axis=1)
            weights = np.zeros_like(anchors, dtype="float32")
            weights[:, 0] = 1
        triangles = checked(data["triangles"], "triangles", "uint32", (None, 3))
        classes = (checked(data["classes"], "classes", "uint8", (len(points),))
                   if "classes" in data else np.zeros(len(points), dtype="u1"))
        clearance = (checked(data["clearance"], "clearance", "float32", (len(points),))
                     if "clearance" in data else np.zeros(len(points), dtype="float32"))
    require(len(triangles) > 0, "Missing replacement triangles")
    size = remove.nbytes + len(points) * POINT.itemsize + triangles.nbytes
    require(size <= available, "Combined detail exceeds 8 MiB")
    require(base + len(points) <= MAX_POINTS, "Too many attachment records")
    # The first eight T09 vertices and twelve triangles are the fitting box.
    require(((remove >= 12) & (remove < FACES)).all(), "Invalid triangle removal")
    require(((anchors >= 8) & (anchors < VERTICES)).all(), "Invalid T09 anchor")
    require(((triangles >= 8) & (triangles < VERTICES + len(points))).all(),
            "Invalid triangle vertex")
    require(((classes <= 4) | (classes == 7) | (classes == 8)).all(), "Unknown or reserved surface class")
    require(((clearance >= 0) & (clearance <= 1)).all(), "Invalid clearance in metres")
    require(np.isfinite(points).all() and in_region(points, classes).all(),
            "Replacement outside the registered hand, foot or mouth in engine metres")
    added = triangles >= VERTICES
    require(np.unique(triangles[added]).size == len(points), "Unreferenced replacement point")
    records = np.empty(len(points), dtype=POINT)
    quantized = quantize(weights)
    # Use the stored weights, not the unquantized input, so the assembled
    # geometry recovers the donor at rest and follows composition changes.
    origin = (rest[anchors] * (quantized.astype("float32") / WEIGHT_MAX)[:, :, None]).sum(axis=1)
    records["delta"] = points - origin
    require((np.linalg.norm(records["delta"], axis=1) <= 0.10).all(), "Offset exceeds 100 mm")
    # Round down to whole micrometres. A nonzero measurement must never be
    # confused with an unavailable one, even below the stored resolution.
    clearance = thickness_limit(rest, points, triangles, clearance)
    microns = np.clip(clearance * 1_000_000, clearance > 0, 65535).astype("uint32")
    records["class"] = (microns << 16) | classes
    records["binding"] = anchors | (quantized << 18)
    triangles[added] += base
    return remove, records, triangles, size


def directed(faces):
    a, b, c = faces.astype("uint64").T
    return np.concatenate([(a << 32) | b, (b << 32) | c, (c << 32) | a])


def check_triangles(faces, original, remove):
    # A directed edge cannot occur twice on an oriented manifold. Check IDs,
    # not spatial area. The upper and lower lip rims can coincide at rest.
    keys = np.sort(faces, axis=1)
    require((keys[:, 1:] != keys[:, :-1]).all(), "Triangle repeats a vertex")
    edges = directed(faces)
    require(np.unique(edges).size == len(edges), "Repeated edge or inconsistent winding")
    # A duplicate with reversed winding can pass the directed edge test.
    require(len(np.unique(keys, axis=0)) == len(keys), "Duplicate replacement triangle")
    if original is None:
        return
    # A retained edge at a cut must have a matching edge on the patch,
    # in the original direction. Detached surfaces can have free rims.
    kept = directed(np.delete(original, remove, axis=0))
    old_to_old = edges[((edges >> 32) < VERTICES) & ((edges & 0xffffffff) < VERTICES)]
    require(not np.isin(old_to_old, kept).any(), "Replacement overlaps a retained T09 edge")
    opposite = (kept << 32) | (kept >> 32)
    cut = np.intersect1d(directed(original[remove]), opposite, assume_unique=True)
    require(np.isin(cut, old_to_old).all(), "Replacement leaves an open T09 seam")


def pack(rest, patches):
    """Return HGD1 bytes, preserving input draw order and per-face winding."""
    rest = Path(rest)
    skin = reference(rest)
    original = None
    if rest.is_dir():
        mesh = json.loads((rest / "manifest.json").read_bytes())["meshes"][1652]
        original = np.fromfile(rest / "data.bin", "<u4", count=3 * FACES,
                               offset=mesh["offset"] + 12 * VERTICES).reshape(-1, 3)
    removed, records, faces = [], [], []
    base = 0
    remaining = MAX_BYTES - HEADER.size
    for patch in patches:
        try:
            ids, vertices, triangles, size = read_patch(Path(patch), skin, base, remaining)
        except (ValueError, EOFError, zipfile.BadZipFile) as error:
            raise ValueError(f"{patch}: {error}") from error
        removed.append(ids)
        records.append(vertices)
        faces.append(triangles)
        base += len(vertices)
        remaining -= size
    require(faces, "No detail patches provided")
    remove = np.concatenate(removed)
    require(len(remove) > 0 and base > 0, "Missing source cuts or replacement points")
    require(len(remove) == len(np.unique(remove)), "Overlapping triangle removals")
    triangles = np.vstack(faces)
    check_triangles(triangles, original, remove)
    header = HEADER.pack(b"HGD1", len(remove), base, len(triangles))
    return b"".join([header, np.sort(remove).astype("<u4", copy=False).tobytes(),
                     *(r.tobytes() for r in records), triangles.astype("<u4", copy=False).tobytes()])


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--rest", required=True, type=Path, help="Pinned assembly directory or T09 .npy")
    parser.add_argument("--output", required=True, type=Path, help="New private detail.bin file")
    parser.add_argument("patches", nargs="+", type=Path)
    args = parser.parse_args()
    try:
        payload = pack(args.rest, args.patches)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        with args.output.open("xb") as stream:
            stream.write(payload)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    _, n, m, t = HEADER.unpack_from(payload)
    print(f"HGD1 removed {n} triangles, added {m} vertices and {t} triangles, {len(payload)} bytes")
    print(f"SHA-256 {hashlib.sha256(payload).hexdigest()}")


if __name__ == "__main__":
    main()
