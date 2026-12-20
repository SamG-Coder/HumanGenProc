"""Compare isolated M1 host captures against the frozen Blender chin and trim oracle."""
import argparse
import hashlib
import json
import math
from itertools import accumulate, pairwise
from pathlib import Path

SOURCE_SHA256 = "841e56e589974c88563634cba50a5cbd3449f94d246fc76b44d28e27625ce9c6"
CAP = 0.003  # metres
# Allow float32 rounding over a seven-point polyline at ~1.54 m world height.
ERROR_M = 1e-6
STATES = ("before", "preview", "applied", "undone")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique_object(items):
    result = dict(items)
    require(len(items) == len(result), "duplicate JSON key")
    return result


def number(value):
    require(type(value) in (float, int) and math.isfinite(value), "invalid coordinate")
    return value


def vector(values):
    require(isinstance(values, list) and len(values) == 3, "expected a three-vector")
    return tuple(map(number, values))


def distances(points):
    return list(accumulate((math.dist(a, b) for a, b in pairwise(points)), initial=0.0))


def clip(points):
    """Resample the source polyline at the original arc knots capped at 3 mm."""
    knots = distances(points)
    if knots[-1] <= CAP:
        return points
    end = next(i for i, distance in enumerate(knots) if distance > CAP)
    ratio = (CAP - knots[end - 1]) / (knots[end] - knots[end - 1])
    tip = [a + ratio * (b - a) for a, b in zip(points[end - 1], points[end], strict=True)]
    return points[:end] + [tip] * (len(points) - end)


def verify_oracle(source, oracle):
    require(oracle["cap_m"] == CAP, "unexpected trim cap")
    targets = []
    edited = 0
    for index, (guide, record) in enumerate(zip(source["strands"], oracle["strands"], strict=True)):
        require(type(record["id"]) is int and record["id"] == guide["id"] == index, "oracle ID")
        points = guide["points"]
        length = distances(points)[-1]
        trimmed = clip(points)
        require(abs(number(record["before_m"]) - length) < 1e-9, f"oracle length {index}")
        require(abs(number(record["after_m"]) - min(CAP, length)) < 1e-9, f"oracle cap {index}")
        require(math.dist(vector(record["tip"]), trimmed[-1]) < 1e-9, f"oracle tip {index}")
        targets.append(trimmed)
        edited += length > CAP
    require(any(r["before_m"] > CAP + ERROR_M for r in oracle["strands"]), "no measurable trim")
    return targets, edited


def check_uploads(rows):
    require(len(rows) == len(STATES), "expected four upload samples")
    for row in rows:
        require(len(row) == 3 and all(type(n) is int and n >= 0 for n in row), "upload counters")
    require(min(rows[0][:2]) > 0, "missing initial uploads")
    for a, b in pairwise(rows):
        require(a[0] == b[0], "skin reuploaded")
        require(b[1] >= a[1] and b[2] >= a[2], "counters regressed")
    require(rows[1][1] > rows[0][1] and rows[3][1] > rows[2][1], "missing hair updates")


def check_state(reference, actual, targets, label):
    faces = actual["triangles"]
    require(faces == reference["triangles"] and all(type(i) is int for f in faces for i in f),
            f"{label} topology")
    vertices = list(map(vector, actual["vertices"]))
    skin = max(math.dist(v, w) for v, w in zip(reference["vertices"], vertices, strict=True))
    require(skin <= ERROR_M, f"{label} skin displacement {skin} m")
    errors = {"skin": skin, "root": 0., "point": 0., "arc": 0., "tip": 0.}
    for guide, strand, expected in zip(reference["strands"], actual["strands"], targets, strict=True):
        key = f"{label} strand {guide['id']}"
        for field in ("id", "triangle"):
            require(type(strand[field]) is int and strand[field] == guide[field], f"{key} {field}")
        weights = vector(strand["weights"])
        require(math.dist(weights, guide["weights"]) < 1e-7, f"{key} weights")
        corners = [vertices[i] for i in faces[strand["triangle"]]]
        anchor = [math.fsum(w * c for w, c in zip(weights, axis)) for axis in zip(*corners)]
        points = list(map(vector, strand["points"]))
        residuals = {
            "root": math.dist(anchor, points[0]),
            "point": max(math.dist(a, b) for a, b in zip(points, expected, strict=True)),
            "arc": abs(distances(points)[-1] - distances(expected)[-1]),
            "tip": math.dist(points[-1], expected[-1]),
        }
        for metric, value in residuals.items():
            require(value <= ERROR_M, f"{key} {metric} error {value} m")
            errors[metric] = max(errors[metric], value)
    return errors


def verify_edit(before, preview, label):
    require(before["vertices"] == preview["vertices"], f"{label} trim changed skin")
    changed = 0
    for a, b in zip(before["strands"], preview["strands"], strict=True):
        require(a["weights"] == b["weights"] and a["points"][0] == b["points"][0],
                f"{label} trim moved anchor")
        length = distances(a["points"])[-1]
        if length <= CAP:
            require(a["points"] == b["points"], f"{label} trim modified short strand {a['id']}")
        elif a["points"] != b["points"]:
            changed += 1
        else:
            require(length - CAP <= ERROR_M, f"{label} untrimmed strand {a['id']}")
    require(changed > 0, f"{label} no-op")
    return changed


def audit(source, oracle, native, web):
    targets, changed = verify_oracle(source, oracle)
    original = [guide["points"] for guide in source["strands"]]
    report = {"strands": len(targets), "expected_shortened": changed, "max_errors_m": {}}
    for label, capture in (("native", native), ("web", web)):
        check_uploads(capture["uploads"])
        require(capture["before"] == capture["undone"], f"{label} undo mismatch")
        require(capture["preview"] == capture["applied"], f"{label} apply mismatch")
        for state in ("before", "preview"):
            patch = capture[state]
            key = f"{label}.{state}"
            expected = targets if state == "preview" else original
            report["max_errors_m"][key] = check_state(source, patch, expected, key)
        report[f"{label}_edited"] = verify_edit(capture["before"], capture["preview"], label)
        require(report[f"{label}_edited"] == changed, f"{label} wrong number of edited strands")
    for state in ("before", "preview"):
        key = f"cross_host.{state}"
        points = [guide["points"] for guide in native[state]["strands"]]
        report["max_errors_m"][key] = check_state(native[state], web[state], points, key)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    directory = parser.parse_args().directory
    raw = (directory / "chin.json").read_bytes()
    require(hashlib.sha256(raw).hexdigest() == SOURCE_SHA256, "unexpected Blender patch hash")
    native, web = directory / "native.json", directory / "web.json"
    require(not native.samefile(web), "expected captures from separate hosts")
    captures = [json.loads(p.read_bytes(), object_pairs_hook=unique_object)
                for p in (directory / "oracle.json", native, web)]
    print(json.dumps(audit(json.loads(raw), *captures), indent=2))


if __name__ == "__main__":
    main()
