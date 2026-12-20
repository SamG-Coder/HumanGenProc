"""Verify the public state ledger and optionally its matching private snapshots."""
import hashlib
import json
import math
import re
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
INDICES = [57, 1000, 1001, 1652]
PIN = "2dd71cced6cf3a290a1811c14e5ecb59987b24a6699c2244ec39f8f57289c573"


def check(condition, text):
    if not condition:
        raise ValueError(text)


def verify(index):
    check(index["manifest_sha256"] == PIN, "Wrong assembly")
    states = index["states"]
    check(set(states) == set(map(str, range(13, 33))), "Incomplete fat settings")
    hashes = set()
    previous = 0
    for p in range(13, 33):
        state = states[str(p)]
        check(state["meshes"] == INDICES and state["bytes"] == 22_092_012, "Layout drift")
        check(0 < state["moved_strands"] <= 204_380, "Unexpected groom response")
        check(0 <= state["max_root_error_mm"] < 0.001, "Root drift")
        deltas = state["max_mm"]
        check(len(deltas) == 4 and all(math.isfinite(d) and d > 0 for d in deltas), "Displacement")
        check(previous < deltas[-1], "Non-increasing maximum skin displacement")
        previous = deltas[-1]
        sha = state["sha256"]
        check(re.fullmatch("[0-9a-f]{64}", sha) and sha not in hashes, "Invalid payload digest")
        hashes.add(sha)


def heights(payload, offset, indices, axis=1, scale=1):
    y = [struct.unpack_from("<fff", payload, offset + i * 12)[axis] * scale for i in indices]
    check(y and all(0.6 <= v <= 1.08 for v in y), "Source cover outside protected band")
    return min(y), max(y)


def private(local, index):
    raw = (local / "assembly/manifest.json").read_bytes()
    check(hashlib.sha256(raw).hexdigest() == PIN, "Unexpected assembly")
    base = json.loads(raw)
    binary = local / "assembly/data.bin"
    digest = hashlib.sha256()
    with binary.open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    check(digest.hexdigest() == base["data_sha256"], "Wrong base payload")
    skin = base["meshes"][INDICES[-1]]
    vertices = skin["vertices"]
    triangles = skin["triangles"]
    with binary.open("rb") as stream:
        stream.seek(skin["offset"])
        surface = stream.read(vertices * 12)
        faces = stream.read(triangles * 12)
        polygons = stream.read(triangles * 4)
        materials = stream.read(skin["polygons"] * 4)
    cover = skin["materials"].index("Privacy | opaque")
    covered = {i for i, (mat,) in enumerate(struct.iter_unpack("<I", materials)) if mat == cover}
    indices = {v for i, (p,) in enumerate(struct.iter_unpack("<I", polygons)) if p in covered
               for v in struct.unpack_from("<III", faces, i * 12)}
    check(len(covered) == 6 and len(indices) == 8, "Unexpected source cover")
    ranges = [heights(surface, 0, indices, axis=2, scale=0.001)]
    offset = sum(base["meshes"][i]["vertices"] for i in INDICES[:-1]) * 12
    for p, state in index["states"].items():
        payload = (local / "fat" / f"{p}.bin").read_bytes()
        check(len(payload) == state["bytes"] and hashlib.sha256(payload).hexdigest() == state["sha256"],
              f"Corrupt snapshot {p}")
        ranges.append(heights(payload, offset, indices))
    print("Source coverage extrema (metres)", min(a for a, _ in ranges), max(b for _, b in ranges))


if __name__ == "__main__":
    ledger = json.loads((HERE / "baseline.json").read_bytes())
    verify(ledger)
    if len(sys.argv) == 2:
        local = Path(sys.argv[1])
        check(ledger == json.loads((local / "fat/index.json").read_bytes()), "Capture drift")
        private(local, ledger)
        print("Checked private source and all 20 snapshots.")
    elif len(sys.argv) == 1:
        print("Public ledger checks passed. No Blender replay.")
    else:
        sys.exit("usage: verify.py [PRIVATE_ROOT]")
