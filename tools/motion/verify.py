"""Verify complete local Blender walk data against the measured motion pin."""
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LOCAL = ROOT / ".local/motion"
INDEX = "eb21168f0a058a4e108ceccad0726b7fa9514e7feb113abd66d1aeef9371df7e"
AUDIT = "e7554f7afc1ab2349b805111277eb75b04fb7ec3f54534de9fa8ca105dde21c9"


def check(state, audit):
    if state["meshes"] != list(range(2164)) or state["bytes"] != 12 * (6730790 + 1433542):
        raise ValueError("Missing or reordered geometry")
    layers = audit["layers"]
    if len(layers) != 25 or sum(layer["count"] for layer in layers.values()) != 2164:
        raise ValueError("Incomplete layer count")
    if any(r["changed"] != r["count"] or not r["max_mm"] > 0 for r in layers.values()):
        raise ValueError("Unmoved object")
    if audit["retriangulated"] or not 0 <= audit["max_root_mm"] <= 0.001:
        raise ValueError("Geometry mismatch")


def pin(file, expected):
    with file.open("rb") as f:
        h = hashlib.sha256()
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    if h.hexdigest() != expected:
        raise ValueError(f"Changed file {file.name}")


def main():
    index = LOCAL / "index.json"
    audit = LOCAL / "audit.json"
    pin(index, INDEX)
    pin(audit, AUDIT)
    rows = json.loads(audit.read_bytes())
    states = json.loads(index.read_bytes())["states"]
    for frame, state in states.items():
        check(state, rows[frame])
        pin(LOCAL / f"{frame}.bin", state["sha256"])
        print(f"Frame {frame} passed")


if __name__ == "__main__":
    main()
