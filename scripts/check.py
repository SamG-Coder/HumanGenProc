"""Offline integrity and cross-table checks for the public reference bundle."""
import csv
import hashlib
import json
import re
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "research"
REF = DATA / "reference"


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def read(path):
    with path.open(encoding="utf8", newline="") as stream:
        reader = csv.DictReader(stream, strict=True)
        names = reader.fieldnames
        require(names and len(names) == len(set(names)), f"{path}: invalid header")
        rows = list(reader)
        require(rows, f"{path}: empty")
        for index, row in enumerate(rows, 2):
            require(None not in row and None not in row.values(), f"{path}:{index}: width")
        return rows


def check_snapshot():
    tables = {}
    expected = set()
    for row in read(REF / "manifest.csv"):
        path = (REF / row["file"]).resolve()
        require(path.is_relative_to(REF) and path not in expected, path)
        expected.add(path)
        require(re.fullmatch("[0-9a-f]{64}", row["source_sha256"]), path)
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        require(digest == row["published_sha256"], f"{path}: digest mismatch")
        require(path.stem not in tables, f"ambiguous table {path.stem}")
        tables[path.stem] = read(path)
        require(len(tables[path.stem]) == int(row["records"]), path)
    require(expected == set(REF.glob("**/*.csv")) - {REF / "manifest.csv", REF / "sources.csv"},
            "manifest coverage")
    require(len(tables) == 23 and sum(map(len, tables.values())) == 8203, "snapshot size")
    urls = [r["url"] for r in read(REF / "sources.csv")]
    require(len(set(urls)) == len(urls) == 76 and all(u.startswith("https://") for u in urls),
            "bibliography")
    return tables


def check_rig(tables):
    nodes = tables["nodes"]
    require(Counter(n["kind"] for n in nodes) == {"joint": 247, "mesh": 218, "region": 21},
            "rig inventory")
    parents = {n["name"]: n["parent"] for n in nodes}
    require(len(parents) == len(nodes) and "" not in parents, "invalid node IDs")
    for name in parents:
        visited = set()
        while name:
            require(name in parents and name not in visited, f"invalid parent chain at {name}")
            visited.add(name)
            name = parents[name]
    controls = tables["controls"]
    require(len({c["id"] for c in controls}) == len(controls) == 165, "control IDs")
    for c in controls:
        require(float(c["min"]) <= float(c["default"]) <= float(c["max"]), c["id"])


def check_geometry(tables):
    counts, hits = Counter(), Counter()
    for r in tables["pairs"]:
        key = r["scenario"], r["layer_a"], r["layer_b"]
        counts[key] += 1
        hits[key] += int(r["crossing_triangle_pairs"])
    require(len(counts) == len(tables["summary"]), "missing contact summaries")
    for r in tables["summary"]:
        key = r["setting"], r["first"], r["second"]
        require((counts.pop(key), hits.pop(key)) == (int(r["object_pairs"]), int(r["triangle_pairs"])), key)

    anatomy = read(DATA / "anatomy.csv")
    metrics = {(r["scope"], r["metric"]): float(r["value"]) for r in anatomy}
    require(len(metrics) == len(anatomy) == 67, "anatomy keys")
    require(sum(v for (s, _), v in metrics.items() if s == "mesh_inventory") == 2164, "meshes")
    lean = 76.33557472876153
    for p, row, rest in zip(range(12, 33), tables["distribution"], tables["rest"], strict=True):
        require(int(row["percent"]) == int(rest["percent"]) == p, p)
        target = lean / 1.1 + lean * p / (100 - p) / 0.9007
        require(abs(target - float(row["target_L"])) < 1e-5, f"volume {p}")
        require(float(rest["volume_L"]) == metrics["rest_volume", f"{p}pct"], p)
    for p in (12, 18, 25, 32):
        frames = [int(r["frame"]) for r in tables[f"final_walk_{p}"]]
        require(frames == list(range(1, 212)), f"walk {p}")


def check_groom():
    rows = read(DATA / "hair.csv")
    require(len({r["region"] for r in rows}) == len(rows) == 22, "groom regions")
    for row in rows:
        require(0 <= int(row["active"]) <= int(row["pool"]), row["region"])
    for field, strands, points in (("pool", 281986, 1978084), ("active", 204380, 1433542)):
        require(sum(int(r[field]) for r in rows) == strands, field)
        require(sum(int(r[field]) * int(r["points"]) for r in rows) == points, field)


def check_docs():
    require(len({r["id"] for r in read(DATA / "life-course.csv")}) == 9, "life sources")
    for path in [*ROOT.glob("*.md"), *ROOT.glob("docs/*.md"), DATA / "README.md"]:
        text = path.read_text(encoding="utf8")
        for link in re.findall(r"\]\(([^)]+)\)", text):
            if not link.startswith(("https://", "#")):
                dest = (path.parent / link.split("#")[0]).resolve()
                require(dest.is_relative_to(ROOT) and dest.exists(), f"{path}: {link}")
        examples = re.findall(r"```json\n(.*?)```", text, re.S)
        for example in examples:
            json.loads(example)
        if path.name == "webmcp.md":
            require(len(examples) >= 10, "missing WebMCP examples")


if __name__ == "__main__":
    snapshot = check_snapshot()
    check_rig(snapshot)
    check_geometry(snapshot)
    check_groom()
    check_docs()
    print("Passed archive, rig, contact, volume, walk, groom and documentation checks.")
