"""Verify a private audit or its portable public summary with the standard library."""
import csv
import hashlib
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
RESEARCH = HERE.parents[1] / "research"


def table(name):
    with (RESEARCH / name).open(encoding="utf8", newline="") as f:
        return list(csv.DictReader(f))


def verify(result, baseline):
    if result != baseline:
        keys = sorted(k for k in result.keys() | baseline.keys() if result.get(k) != baseline.get(k))
        raise ValueError(f"Snapshot drift in {keys}. Inspect local mapping before updating the pin.")
    if result["issue_count"] or result["frame"] != 240 or result["pose"] != "REST":
        raise ValueError("Invalid freeze state")
    inventory = result["inventory"]
    layers = [r for r in table("anatomy.csv") if r["scope"] == "mesh_inventory"]
    hair = table("hair.csv")
    if len(layers) != result["layers"] or len(hair) != result["regions"]:
        raise ValueError("Layer or region count mismatch")
    if sum(int(r["value"]) for r in layers) != inventory["meshes"]:
        raise ValueError("Mesh count mismatch")
    for field, count, points in (("active", "active", "points"), ("pool", "candidates", "candidate_points")):
        if (sum(int(r[field]) for r in hair) != inventory[count]
                or sum(int(r[field]) * int(r["points"]) for r in hair) != inventory[points]):
            raise ValueError(f"Unexpected {field} counts")


def main(directory=None):
    baseline = json.loads((HERE / "baseline.json").read_bytes())
    if directory is None:
        verify(baseline, baseline)
        print("Public inventory agrees with the archived summary. Blender was not run.")
        return
    summary = json.loads((directory / "summary.json").read_bytes())
    verify(summary, baseline)
    mapping = (directory / "mapping.json").read_bytes()
    if hashlib.sha256(mapping).hexdigest() != summary["mapping_sha256"]:
        raise ValueError("Local mapping digest mismatch")
    print("Local Blender freeze matches the pinned run.")


if __name__ == "__main__":
    main(*(Path(a) for a in sys.argv[1:]))
