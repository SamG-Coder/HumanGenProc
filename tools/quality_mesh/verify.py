"""Verify aggregate layer counts and optional private render-level binary."""
import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
BASE = "2dd71cced6cf3a290a1811c14e5ecb59987b24a6699c2244ec39f8f57289c573"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    sha = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            sha.update(block)
    return sha.hexdigest()


def verify(summary):
    layers = summary["layers"]
    public = json.loads((HERE.parent / "reference/baseline.json").read_bytes())
    require(len(layers) == public["layers"], "Missing anatomy layer")
    expected = {"T04": 374, "T05": 8, "T08": 75}
    counts = Counter()
    for layer, row in layers.items():
        require(row.get("subdivided", 0) == expected.get(layer[:3], 0), layer)
        require(row.get("POINT", 0) + row.get("CORNER", 0) == row["objects"], layer)
        counts.update(row)
    require(counts == Counter(summary["total"]), "Layer total mismatch")
    require(counts["objects"] == public["inventory"]["meshes"], "Incomplete object set")
    require(counts["base_vertices"] == public["inventory"]["vertices"], "Wrong base")
    require(counts["base_triangles"] == 13_408_377, "Wrong triangulation")
    require(counts["base_vertices"] + counts["added_vertices"] == 12_471_853, "Vertex drift")
    require(counts["base_triangles"] + counts["added_triangles"] == 24_886_457, "Triangle drift")
    require(counts["added_polygons"] + public["inventory"]["polygons"] == 15_893_563, "Polygon drift")


def verify_private(summary, local):
    folder = local / "quality_mesh"
    manifest = folder / "render.json"
    base = local / "assembly/manifest.json"
    require(digest(base) == BASE, "Base hash mismatch")
    require(digest(manifest) == summary["manifest_sha256"], "Render manifest mismatch")
    require(digest(folder / "render.bin") == summary["data_sha256"], "Render payload mismatch")
    require(json.loads((folder / "summary.json").read_bytes()) == summary, "Unexpected layer report")
    source = json.loads(base.read_bytes())
    pack = json.loads(manifest.read_bytes())
    require(pack["base_manifest_sha256"] == BASE and pack["source_sha256"] == source["source_sha256"],
            "Wrong source")
    require(pack["data_sha256"] == summary["data_sha256"], "Wrong payload")
    previous, offset = -1, 0
    totals = Counter()
    for mesh in pack["meshes"]:
        index = mesh["index"]
        require(index > previous and mesh["offset"] == offset, "Unordered or misaligned stream")
        previous = index
        orig = source["meshes"][index]
        for field in ("name", "layer", "materials"):
            require(mesh[field] == orig[field], f"Unexpected {field}")
        require(mesh["triangles"] == mesh["polygons"] * 2, "Expected subdivided quads")
        offset += mesh["vertices"] * 24 + mesh["triangles"] * 16 + mesh["polygons"] * 4
        totals[mesh["layer"]] += 1
    require(offset == summary["size"] == (folder / "render.bin").stat().st_size, "Wrong byte count")
    require(totals == Counter({k: v.get("subdivided", 0) for k, v in summary["layers"].items()}),
            "Wrong layers")


if __name__ == "__main__":
    data = json.loads((HERE / "baseline.json").read_bytes())
    verify(data)
    if len(sys.argv) == 2:
        verify_private(data, Path(sys.argv[1]))
        print("Verified the private render supplement and its base assembly.")
    elif len(sys.argv) == 1:
        print("Public counts verified. Private render geometry not checked.")
    else:
        sys.exit("Usage: python tools/quality_mesh/verify.py [LOCAL]")
