"""Independent arc-length oracle for Blender guide polylines, in metres."""
import json
import math
from bisect import bisect_left
from itertools import accumulate, pairwise
from pathlib import Path

LOCAL = Path(__file__).resolve().parents[2] / ".local"
CAP = 0.003


def trim(guide, cap):
    if not (math.isfinite(cap) and cap > 0):
        raise ValueError("Invalid length cap")
    points = guide["points"]
    if len(points) < 2 or not all(len(p) == 3 and all(map(math.isfinite, p)) for p in points):
        raise ValueError("Invalid guide")
    lengths = [math.dist(a, b) for a, b in pairwise(points)]
    if min(lengths) <= 0 or not math.isfinite(sum(lengths)):
        raise ValueError("Degenerate guide")
    distances = list(accumulate(lengths, initial=0.0))
    target = min(cap, distances[-1])
    end = bisect_left(distances, target)
    if distances[end] == target:
        tip = points[end]
    else:
        t = (target - distances[end - 1]) / lengths[end - 1]
        tip = [a + t * (b - a) for a, b in zip(points[end - 1], points[end], strict=True)]
    return {"id": guide["id"], "before_m": distances[-1], "after_m": target, "tip": tip}


def main():
    data = json.loads((LOCAL / "chin.json").read_text(encoding="utf-8"))
    rows = [trim(guide, CAP) for guide in data["strands"]]
    changed = sum(r["before_m"] > CAP for r in rows)
    if not 0 < changed < len(rows):
        raise ValueError("Fixture must exercise both shortened and untouched strands")
    output = {"cap_m": CAP, "strands": rows}
    temp = LOCAL / "oracle.tmp"
    temp.write_text(json.dumps(output, allow_nan=False, separators=(",", ":")), encoding="utf-8")
    temp.replace(LOCAL / "oracle.json")
    print("Shortened", changed, "untouched", len(rows) - changed)
    for field in ("before_m", "after_m"):
        print(field, "total", math.fsum(row[field] for row in rows))


if __name__ == "__main__":
    main()
