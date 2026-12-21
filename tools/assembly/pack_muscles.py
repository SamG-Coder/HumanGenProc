"""Match Blender's evaluated groups to the actual private draw order."""

from hashlib import sha256
import json
from pathlib import Path
import struct
import sys
import zlib
import numpy as np
from scipy.spatial import cKDTree

PINS = {
    "full": "41db0384122479a99a953c2189e9d5a519401cc2e3ae09c83da128e4cac20daf",
    "viewport": "5ada6ff1596e025b2bb118857222012ee96d9f76b455545d592659e9294c56b9",
}
BASE = "dcd13d31749413c89ad42b9f7a616d766b4aa31d56d7d4ab893400b9143c9604"


def pages(src, lod):
    raw = (src / f"{lod}.json").read_bytes()
    if sha256(raw).hexdigest() != PINS[lod]:
        raise ValueError("Unknown draw manifest")
    for i, c in enumerate(json.loads(raw)["chunks"]):
        if c["pages"][0]["layer"] not in (13, 14):
            continue
        data = (src / f"{lod}-{i:03}.bin").read_bytes()
        if sha256(data).hexdigest() != c["sha256"]:
            raise ValueError("Raw page digest mismatch")
        at = 0
        for p in c["pages"]:
            n = p["vertices"]
            xyz = np.frombuffer(data, "<f4", 6 * n, at).reshape(-1, 6)[:, [0, 2, 1]] * [
                1000.0,
                -1000.0,
                1000.0,
            ]
            yield p, xyz
            at += 24 * n + ((6 * p["triangles"] + 3) // 4) * 4
        if at != len(data):
            raise ValueError("Page size mismatch")


def bind(src, work, lod):
    data = np.load(work / f"muscle-{lod}.npz")
    tree = cKDTree(data["xyz"])
    weights = data["rows"]
    seen = np.zeros(len(weights), bool)
    offset = {13: 0, 14: 0}
    for p, xyz in reversed(list(pages(src, lod))):
        layer = p["layer"]
        first = offset[layer]
        offset[layer] += 3 * p["triangles"]
        d, ids = tree.query(xyz, distance_upper_bound=0.001, workers=6)
        keep = np.isfinite(d)
        if not keep.any():
            continue
        seen[ids[keep]] = True
        # Fixed number of bytes per vertex, only on runs with a binding.
        where = np.flatnonzero(keep)
        for segment in np.split(where, np.flatnonzero(np.diff(where) > 1) + 1):
            w = weights[ids[segment]]
            width = np.count_nonzero(w[:, :, 1], axis=1).max()
            yield (layer, first, 3 * p["triangles"], int(segment[0]), len(segment), int(width)), w[
                :, :width
            ]
    print(lod, "matched", seen.sum(), len(seen), flush=True)
    if not seen.all():
        missing = tree.data[~seen]
        # Different seams can share a position. Reject ambiguous bone IDs.
        d, idx = cKDTree(tree.data[seen]).query(missing)
        delta = abs(weights[~seen].astype(int) - weights[seen][idx]).max()
        print("coincident", d.max(), delta)
        if (
            d.max() < 0.001
            and delta <= 1
            and np.array_equal(weights[~seen, :, 0], weights[seen][idx, :, 0])
        ):
            return
        raise ValueError("Unmapped Blender vertices")


def pack(src, work):
    original = (work / "walk.bin").read_bytes()
    if sha256(original).hexdigest() != BASE:
        raise ValueError("Unexpected walk")
    records = {}
    data = bytearray()
    for lod in PINS:
        for (layer, first, count, start, n, width), w in bind(src, work, lod):
            key = (layer, first, count, int(lod == "full"))
            records.setdefault(key, []).append((start, n, width, len(data) // 4))
            data.extend(w.tobytes())
            data.extend(bytes(-len(data) % 4))
    print("max runs", max(map(len, records.values())))
    header = [len(records)]
    for key, runs in sorted(records.items()):
        end = 0
        header.extend([*key, len(runs)])
        for start, n, width, index in runs:
            if start < end:
                raise ValueError("Ambiguous draw identity")
            end = start + n
            header.extend([start, n, width, index])
    raw = np.array(header, dtype="<u4").tobytes() + data
    compressed = zlib.compress(raw, 6)
    blob = original + struct.pack("<I", len(raw)) + compressed
    print(len(header), len(data), len(blob), sha256(blob).hexdigest())
    (work / "walk-muscles.bin").write_bytes(blob)


if __name__ == "__main__":
    pack(Path(sys.argv[1]), Path(sys.argv[2]))
