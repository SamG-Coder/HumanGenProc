"""Verify the private pack without loading Blender or any mesh into memory."""
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MANIFEST = "2dd71cced6cf3a290a1811c14e5ecb59987b24a6699c2244ec39f8f57289c573"


def layout(data):
    names = set()
    cursor = 0
    for kind, fields in (("meshes", ("vertices", "triangles", "polygons")), ("hair", ("strands", "points"))):
        for entry in data[kind]:
            key = (kind, entry["name"])
            if key in names or entry["offset"] != cursor:
                raise ValueError(f"Duplicate or discontiguous record {key}")
            names.add(key)
            counts = [entry[k] for k in fields]
            if any(type(c) is not int or c < 0 for c in counts):
                raise ValueError(f"Invalid counts {key}")
            if kind == "meshes":
                vertices, triangles, polygons = counts
                if not min(counts) or triangles < polygons or not entry["materials"]:
                    raise ValueError(f"Empty mesh or missing material {key}")
                cursor += 12 * vertices + 16 * triangles + 4 * polygons
            else:
                strands, points = counts
                if points < 2:
                    raise ValueError(f"Missing curve points {key}")
                cursor += strands * (16 * points + 24)
    return cursor


def verify(path):
    raw = (path / "manifest.json").read_bytes()
    if hashlib.sha256(raw).hexdigest() != MANIFEST:
        raise ValueError("Manifest differs from the approved assembly")
    data = json.loads(raw)
    binary = path / "data.bin"
    if layout(data) != binary.stat().st_size:
        raise ValueError("Incorrect payload length")
    digest = hashlib.sha256()
    with binary.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    if digest.hexdigest() != data["data_sha256"]:
        raise ValueError("Payload hash mismatch")
    print("Pinned Blender assembly matches both file hashes and stream layout.")


if __name__ == "__main__":
    verify(ROOT / ".local/assembly")
