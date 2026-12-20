"""Validate local state lengths, hashes and triangle patch extents."""
import hashlib
import json
from pathlib import Path
import struct

LOCAL = Path(__file__).resolve().parents[2] / ".local"
INDEX = "61934802068b65b61f6440c44c41fece60befd18aa18104a0dbaf4ea28c3f578"


def patch_count(data, meshes):
    offset = changes = 0
    previous = -1
    while offset < len(data):
        i, count = struct.unpack_from("<II", data, offset)
        offset += 8
        if i not in meshes or i <= previous or not count:
            raise ValueError("Invalid mesh patch")
        previous = i
        last = -1
        for _ in range(count):
            row, *indices = struct.unpack_from("<IIII", data, offset)
            offset += 16
            if not last < row < meshes[i]["triangles"] or max(indices) >= meshes[i]["vertices"]:
                raise ValueError("Invalid triangle replacement")
            last = row
        changes += count
    return changes


def main():
    folder = LOCAL / "render_states"
    raw = (folder / "index.json").read_bytes()
    if hashlib.sha256(raw).hexdigest() != INDEX:
        raise ValueError("State index drift")
    render = json.loads((LOCAL / "quality_mesh/render.json").read_bytes())
    rows = {m["index"]: m for m in render["meshes"]}
    for key, state in json.loads(raw).items():
        meshes = {i: rows[i] for i in state["meshes"]}
        n = sum(m["vertices"] * 24 for m in meshes.values())
        file = folder / (key + ".bin")
        if file.stat().st_size != state["bytes"] or file.stat().st_size < n:
            raise ValueError("Invalid length")
        with file.open("rb") as stream:
            h = hashlib.sha256()
            for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                h.update(chunk)
            if h.hexdigest() != state["sha256"]:
                raise ValueError("File drift " + key)
            stream.seek(n)
            print(key, len(meshes), "meshes", patch_count(stream.read(), meshes), "patches")


if __name__ == "__main__":
    main()
