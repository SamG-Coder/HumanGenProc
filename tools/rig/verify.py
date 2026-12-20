"""Validate the public aggregate or a newly extracted local rig report."""
import csv
import hashlib
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent


def require(ok, label):
    if not ok:
        raise ValueError(label)


def verify(report):
    ref = json.loads((HERE.parent / "reference/baseline.json").read_bytes())
    require(report["source"] == ref["inputs"]["Groom.blend"] and report["frame"] == ref["frame"],
            "Source mismatch")
    require(report["meshes"] == ref["inventory"]["meshes"], "Mesh count")
    with (HERE.parents[1] / "research/anatomy.csv").open(encoding="utf8") as f:
        groups = {r["metric"]: int(r["value"]) for r in csv.DictReader(f) if r["scope"] == "mesh_inventory"}
    layers = report["layers"]
    require({" ".join(k.split()): sum(v.values()) for k, v in layers.items()} == groups, "Layer mismatch")
    require(sum(report["bindings"].values()) == report["meshes"], "Binding total")
    require(report["bindings"] == {"rigid": 218, "weighted": 1922, "via_helper": 22, "indirect": 2},
            "Binding classes")
    for kind, count in report["bindings"].items():
        require(sum(v.get(kind, 0) for v in layers.values()) == count, "Binding distribution")
    require(report["deform_bones"] == report["linked_rigid_bones"] == 218, "Deform bone count")
    require(report["archived_nodes"] == 486 and report["archived_controls"] == 165, "Rig inventory")
    require(report["base_vertices"] == 2421607, "Base vertex count")
    for key in ("parent_differences", "limit_or_default_differences", "no_driver_reference",
                "unweighted", "affected_meshes", "nonunit"):
        require(report[key] == 0, key)
    for key in ("largest_head_delta_mm", "largest_tail_delta_mm"):
        require(0 <= report[key] < 0.0001, key)


def main(directory=None):
    baseline = json.loads((HERE / "baseline.json").read_bytes())
    verify(baseline)
    if directory:
        report = json.loads((directory / "summary.json").read_bytes())
        require(report == baseline, "Rig report changed")
        sha = hashlib.sha256((directory / "rig.json").read_bytes()).hexdigest()
        require(sha == baseline["census_sha256"], "Rig census digest changed")
        print("Verified archived links and private rig census.")
    else:
        print("Public aggregate checks passed. No Blender invocation.")


if __name__ == "__main__":
    main(*(Path(a) for a in sys.argv[1:]))
