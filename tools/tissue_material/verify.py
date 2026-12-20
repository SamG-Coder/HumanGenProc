"""Verify portable tissue measurements, optionally with the two local colour fields."""
from pathlib import Path
import hashlib
import json
import sys

HERE = Path(__file__).resolve().parent


def verify(folder=None):
    for filename, key, count, slots, samples in (
        ("baseline", "attributes", 24, 2790, 7647898),
        ("render", "render", 17, 841, 12814741),
    ):
        report = json.loads((HERE / (filename + ".json")).read_bytes())
        rows = report["materials"]
        if (len(rows), sum(r["slots"] for r in rows.values()),
                sum(r["samples"] for r in rows.values())) != (count, slots, samples):
            raise ValueError(f"Unexpected {key} sample coverage")
        for material, row in rows.items():
            if not all(0 <= x <= 1 for x in row["mean"] + [row["roughness"], row["coat"], row["subsurface"]]):
                raise ValueError(material)
        if folder:
            packed = (folder / (key + ".bin")).read_bytes()
            if len(packed) != report["size"] or hashlib.sha256(packed).hexdigest() != report["sha256"]:
                raise ValueError(f"{key} digest mismatch")
        print(key, "verified local field" if folder else "verified public statistics")


if __name__ == "__main__":
    verify(*(Path(arg) for arg in sys.argv[1:]))
