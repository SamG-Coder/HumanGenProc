"""Offline integrity test for the private masked plots and public scalar summary."""
import hashlib
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
HEADER = b"P6\n1024 1920\n255\n"
ROW = 1024 * 3
COVER = bytes((0, 90, 255)) * (850 * 1024)


def verify_image(data, sha):
    if not data.startswith(HEADER) or len(data) != len(HEADER) + ROW * 1920:
        raise ValueError("Unexpected PPM layout")
    if data[len(HEADER) + ROW * 570:len(HEADER) + ROW * 1420] != COVER:
        raise ValueError("Blue mask compromised")
    if hashlib.sha256(data).hexdigest() != sha:
        raise ValueError("Depth image drift")


def main(folder=None):
    baseline = json.loads((HERE / "baseline.json").read_bytes())
    ref = json.loads((HERE.parent / "reference/baseline.json").read_bytes())
    if folder and baseline != json.loads((folder / "depth.json").read_bytes()):
        raise ValueError("Depth metrics drift")
    if any(ref[key] != baseline[key] for key in ("mapping_sha256", "frame")):
        raise ValueError("Wrong reference")
    rows = baseline["layers"]
    if len(rows) != ref["layers"] + 2:
        raise ValueError("Layer count changed")
    for key, row in rows.items():
        for view in ("front", "side"):
            item = row[view]
            if not 0 <= item["covered_occupied_px"] <= item["occupied_px"] <= 1024 * 1920:
                raise ValueError(f"Invalid occupancy for {key} {view}")
            if folder:
                verify_image((folder / f"{key}-{view}.ppm").read_bytes(), item["masked_ppm_sha256"])
    groups = [r["inventory"] for key, r in rows.items() if key not in ("combined", "groom")]
    if sum(r["meshes"] for r in groups) != ref["inventory"]["meshes"]:
        raise ValueError("Mesh count changed")
    if sum(r["triangles"] for r in groups) != rows["combined"]["inventory"]["triangles"]:
        raise ValueError("Triangle count changed")
    for k in ("active", "points"):
        if rows["groom"]["inventory"][k] != ref["inventory"][k]:
            raise ValueError("Active groom changed")
    print("Private plots verified." if folder else "Public statistics consistent. No Blender replay.")


if __name__ == "__main__":
    main(*(Path(a) for a in sys.argv[1:]))
