"""Crosswalk archived skeletal slots to original rig nodes and evaluated meshes."""

import argparse
import csv
import hashlib
import io
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
REFERENCE = HERE.parents[1] / "research/reference"
BASELINE = "27c8c93f52b4c44ec5c562071e1f314d830ec58d80b1fdbb727445d972f360bc"
TEETH = {f"Tooth {i:02}" for i in range(1, 33)}
COLUMNS = (
    "bone", "side", "region", "initial_review", "review_3d_basis",
    "node_kind", "mesh", "collection", "mesh_parent", "nearest_joint",
)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique(pairs):
    result = {}
    for key, value in pairs:
        require(key and key not in result, f"Missing or ambiguous key {key!r}")
        result[key] = value
    return result


def load_csv(name, key):
    with (REFERENCE / name).open(encoding="utf8", newline="") as source:
        return unique((row[key], row) for row in csv.DictReader(source, strict=True))


def inputs():
    return (
        load_csv("PSN511/bones.csv", "bone"),
        load_csv("PSN511/review-3d.csv", "bone"),
        load_csv("PSN511-motion/checks/nodes.csv", "name"),
    )


def nearest_joint(mesh, nodes):
    visited = set()
    while True:
        require(mesh in nodes and mesh not in visited, f"Invalid parent chain at {mesh}")
        visited.add(mesh)
        node = nodes[mesh]
        if node["kind"] == "joint":
            return mesh
        require(node["kind"] == "mesh", f"Unexpected mesh ancestor {mesh}")
        mesh = node["parent"]


def crosswalk(slots, audits, nodes):
    require(len(slots) == 206 and slots.keys() == audits.keys(), "Slot inventories differ")
    meshes = {n for n, row in nodes.items() if row["kind"] == "mesh"}
    regions = {n for n, row in nodes.items() if row["kind"] == "region"}
    expected_regions = {
        n for n, row in slots.items()
        if row["region"] in ("Cranium", "Face") and n != "Mandible"
    }
    require(len(regions) == 21 and regions == expected_regions, "Cranial region mismatch")
    require(meshes == (slots.keys() - regions) | {"Cranium"} | TEETH, "Rig mesh mismatch")
    require(all(nodes[n]["region"] == "Teeth" for n in TEETH), "Unexpected dental mapping")
    result = []
    for name, slot in slots.items():
        side = name.rpartition(" - ")[2] if " - " in name else "midline"
        require(side == slot["side"], f"Side mismatch for {name}")
        node = nodes[name]
        mesh = name
        if name in regions:
            require(node["region"] == "Sutures" and node["parent"] == "Cranium",
                    f"Unresolved composite {name}")
            mesh = node["parent"]
        result.append({
            "bone": name, "side": side, "region": slot["region"],
            "initial_review": slot["review"], "review_3d_basis": audits[name]["basis"],
            "node_kind": node["kind"], "mesh": mesh,
            "collection": "Cranium" if name in regions else slot["region"],
            "mesh_parent": nodes[mesh]["parent"], "nearest_joint": nearest_joint(mesh, nodes),
        })
    return result


def compare(rows, inventory):
    expected = {row["mesh"]: row["collection"] for row in rows}
    expected.update(dict.fromkeys(TEETH, "Dentition"))
    collections = set(expected.values())
    actual = {k: v[0] for k, v in inventory.items() if v[0] in collections}
    require(expected == actual, "Evaluated skeleton name or collection mismatch")
    for name in expected:
        require(len(inventory[name]) >= 3 and min(inventory[name][1:3]) > 0, f"Empty mesh {name}")


def check_source(path, rows):
    raw = path.read_bytes()
    require(hashlib.sha256(raw).hexdigest() == BASELINE, "Unexpected Blender report revision")
    report = json.loads(raw, object_pairs_hook=unique)
    require(not report["issues"] and len(report["rows"]) == 2164, "Incomplete scene report")
    compare(rows, report["rows"])


def serialise(rows):
    stream = io.StringIO()
    writer = csv.DictWriter(stream, COLUMNS, lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    return stream.getvalue().encode("utf8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, help="Original hair-eyes.json")
    parser.add_argument("--write", action="store_true", help="Regenerate public CSV")
    args = parser.parse_args()
    rows = crosswalk(*inputs())
    if args.source:
        check_source(args.source, rows)
        print("Checked the original Blender inventory, including 32 excluded teeth.")
    output = HERE / "slots.csv"
    if args.write:
        if not args.source:
            parser.error("--write requires --source")
        output.write_bytes(serialise(rows))
    require(serialise(rows) == output.read_bytes(), "Public slot crosswalk drifted")
    print(f"{len(rows)} slots, {len({r['mesh'] for r in rows})} meshes, "
          f"{len({r['nearest_joint'] for r in rows})} nearest joint nodes")
