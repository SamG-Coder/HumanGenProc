"""Independent tests for full-assembly gaze captures and the inherited eye defect."""

import hashlib
import json
import math
import sys
from pathlib import Path
from struct import iter_unpack

HERE = Path(__file__).resolve().parent
LOCAL = HERE.parents[1] / ".local"
FRAMES = {
    "left": (256, [23, 0, 0]),
    "right": (273, [-24, 0, 0]),
    "up": (291, [0, 16, 0]),
    "down": (310, [0, -21, 0]),
    "converge": (351, [0, 0, 5]),
}


def require(test, message):
    if not test:
        raise ValueError(message)


def pivot(side, controls):
    """Re-evaluate integrate.py's elliptical gaze driver in degrees."""
    horizontal, vertical, converge = controls
    sign = {"L": 1, "R": -1}[side]
    h = horizontal - sign * converge
    x_limit = 54.4 if sign * h > 0 else 53.3
    y_limit = 47.3 if vertical > 0 else 59.5
    scale = max(1, math.hypot(h / x_limit, vertical / y_limit))
    return [-vertical / scale, 0.0, h / scale]


def verify(summary):
    require(set(summary["audit"]) == set(FRAMES), "Missing gaze pose")
    require(
        summary["keys"] == ["Look left", "Look up", "Converge"], "Controller mismatch"
    )
    for key, (frame, controls) in FRAMES.items():
        state = summary["audit"][key]
        require(state["frame"] == frame and state["control"] == controls, key)
        require(0 <= state["root_error_mm"] < 0.001, "Detached hair")
        for side in ("L", "R"):
            require(
                math.dist(pivot(side, controls), state["angles"][side]) < 1e-4,
                key + " driver",
            )
            for name in (
                "Iris",
                "Lens",
                "Cornea",
                "Sclera",
                "Lateral rectus muscle",
                "Superior oblique muscle",
            ):
                require(
                    state["maximum_mm"][name + "." + side.lower()] > 0,
                    name + " did not move",
                )
        if key in ("up", "down"):
            for side in ("l", "r"):
                require(
                    state["maximum_mm"]["Superior tarsus." + side] > 0,
                    "Tarsus not moving",
                )
                require(
                    state["hair_mm"]["Upper lashes " + side.upper()] > 0,
                    "Lashes not moving",
                )


def inspect(folder):
    audit = json.loads((folder / "audit.json").read_bytes())
    verify(audit)
    pack = folder.parent / "assembly"
    manifest = json.loads((pack / "manifest.json").read_bytes())
    states = json.loads((folder / "index.json").read_bytes())["states"]
    guides = sum(row["strands"] * row["points"] for row in manifest["hair"])
    for key in FRAMES:
        indices = states[key]["meshes"]
        require(indices == sorted(set(indices)) and indices[0] >= 0, key)
        meshes = [manifest["meshes"][i] for i in indices]
        require(
            [m["name"] for m in meshes] == list(audit["audit"][key]["maximum_mm"]), key
        )
        raw = (folder / (key + ".bin")).read_bytes()
        require(
            len(raw)
            == states[key]["bytes"]
            == 12 * (guides + sum(m["vertices"] for m in meshes)),
            key,
        )
        require(
            hashlib.sha256(raw).hexdigest() == states[key]["sha256"], "Digest mismatch"
        )
    # Test the archived discrepancy independently of the gaze drivers.
    means = {}
    with (pack / "data.bin").open("rb") as stream:
        for mesh in manifest["meshes"]:
            if mesh["name"].split(".")[0] in ("Zonular fibres", "Lens"):
                stream.seek(mesh["offset"])
                points = iter_unpack("<fff", stream.read(12 * mesh["vertices"]))
                means[mesh["name"]] = (
                    math.fsum(x for x, y, z in points) / mesh["vertices"]
                )
    print("Source X centroids in mm", means)
    require(
        means["Zonular fibres.r"] > 0 > means["Lens.r"], "Review changed source defect"
    )
    require(means["Zonular fibres.l"] > 0 and means["Lens.l"] > 0, "Review left orbit")
    print("Five states verified. Right zonular fibres remain on the wrong side.")


if __name__ == "__main__":
    if len(sys.argv) == 1:
        verify(json.loads((HERE / "summary.json").read_bytes()))
        print("Verified recorded gaze values without loading the private geometry.")
    else:
        inspect(Path(sys.argv[1]))
