"""Offline HGR1 validator. Only accept the fixed, audited rest records."""
from array import array
from collections import Counter
import hashlib
import json
import math
from pathlib import Path
import re
import struct
import sys
import zlib


BONES_SHA256 = "181869a8cccc6471b429814eda894f506cf3b1a68f9f00e9427e07231ffa2a83"
PACK_BYTES = 17_778_602
PACK_SHA256 = "43e7ba7e62b87b0092217549485ccd0dfd68e5637d1a81d4384c559fcdbb0a7c"
RAW_BYTES = 69_671_467
RAW_SHA256 = "7460ec03379c69ceda2e138ae405e0c5af9b3ddf56b33442de27e7761e07cad8"
HEADER_BYTES = 516_881
BONE_KINDS = {"joint": 247, "region": 21, "mesh": 218, "control": 45, "helper": 1}
OBJECT_KINDS = {"rigid": 218, "weighted": 1922, "via_helper": 22, "indirect": 2}
OBJECT_FIELDS = {
    "rigid": {"name", "kind", "bone", "parent_inverse"},
    "weighted": {"name", "kind", "vertices", "influences", "offset"},
    "via_helper": {"name", "kind", "helper"},
    "indirect": {"name", "kind", "references"},
}


def require(ok, label):
    if not ok:
        raise ValueError(label)


def canonical(value):
    return json.dumps(value, allow_nan=False, separators=(",", ":"), sort_keys=True).encode()


def bones_text(bones):
    return b"[\n" + b",\n".join(canonical(row) for row in bones) + b"\n]\n"


def valid_name(name):
    return type(name) is str and re.fullmatch(r"[-a-zA-Z0-9 ._+|()*]{1,63}", name)


def vector(value, count):
    return type(value) is list and len(value) == count and all(
        type(v) is float and math.isfinite(v) and abs(v) < 4096. for v in value)


def index(value, size):
    return type(value) is int and 0 <= value < size


def verify_matrix(mat):
    require(vector(mat, 16) and mat[12:] == [0., 0., 0., 1.], "Invalid affine rest matrix")
    for i in range(3):
        for j in range(i, 3):
            dot = sum(mat[4 * k + i] * mat[4 * k + j] for k in range(3))
            require(abs(dot - (i == j)) < 0.0002, "Unexpected rest basis")
    determinant = sum(mat[i] * (mat[4 + (i + 1) % 3] * mat[8 + (i + 2) % 3]
                                - mat[4 + (i + 2) % 3] * mat[8 + (i + 1) % 3]) for i in range(3))
    require(determinant > 0, "Reflected rest basis")


def verify_bones(bones):
    require(type(bones) is list and len(bones) == 532, "Expected the complete rest skeleton")
    seen, roots, kinds = set(), [], Counter()
    for i, b in enumerate(bones):
        require(type(b) is dict and b.keys() == {"name", "kind", "parent", "deform",
                                                "head", "tail", "matrix"}, "Unknown bone field")
        require(valid_name(b["name"]) and b["name"] not in seen, "Invalid bone ID")
        seen.add(b["name"])
        if b["parent"] is None:
            roots.append(i)
        else:
            require(index(b["parent"], i), "Invalid bone parent")
        require(type(b["kind"]) is str and b["kind"] in BONE_KINDS
                and b["deform"] is (b["kind"] == "mesh"), "Unexpected deform flag")
        kinds[b["kind"]] += 1
        head, tail, mat = b["head"], b["tail"], b["matrix"]
        require(vector(head, 3) and vector(tail, 3), "Invalid endpoints")
        verify_matrix(mat)
        length = math.dist(head, tail)
        require(length > 0 and math.dist(head, mat[3:12:4]) < .001 and
                math.dist(tail, [head[k] + length * mat[k * 4 + 1] for k in range(3)]) < .001,
                "Rest matrix does not match axis")
    require(roots == [0, 488, 531] and kinds == BONE_KINDS, "Unexpected hierarchy")
    require(hashlib.sha256(bones_text(bones)).hexdigest() == BONES_SHA256, "Changed bone table")


def column(buf, code):
    if sys.byteorder == "little":
        return buf.cast(code)
    items = array(code)
    items.frombytes(buf)
    items.byteswap()
    return items


def check_rows(data, start, vertices, influences, deform, used):
    """Read one object's CSR arrays. No coordinate or arbitrary data section exists."""
    require(index(vertices, 2_421_608) and vertices > 0 and index(influences, 9_910_078)
            and vertices <= influences <= 29 * vertices, "Invalid object weight counts")
    joints = start + 4 * (vertices + 1)
    values = joints + 2 * influences
    end = values + 4 * influences
    require(end <= len(data), "Truncated weight rows")
    rows = column(data[start:joints], "I")
    ids = column(data[joints:values], "H")
    weights = column(data[values:end], "f")
    require(rows[0] == 0 and rows[-1] == influences, "Invalid weight span")
    for vertex in range(vertices):
        a, b = rows[vertex], rows[vertex + 1]
        require(a < b <= min(a + 29, influences), "Empty or invalid weight row")
        seen = set()
        total = 0.
        for j in range(a, b):
            joint, weight = ids[j], weights[j]
            if joint not in deform or joint in seen or not 0 < weight <= 1.0001:
                raise ValueError("Invalid weight or influence")
            seen.add(joint)
            total += weight
        require(abs(total - 1.) <= 1e-4, "Non-unit weight row")
        used.update(seen)
    return end


def check_bindings(header, data):
    require(type(header) is dict and header.keys() == {"bones", "helpers", "objects"},
            "Unexpected rig fields")
    bones, helpers, objects = header["bones"], header["helpers"], header["objects"]
    verify_bones(bones)
    require(type(helpers) is list and len(helpers) == 2, "Missing eye attachments")
    for side, h in zip(("L", "R"), helpers):
        require(type(h) is dict and h.keys() == {"name", "bone", "parent_inverse", "basis"}
                and h["name"] == "Globe." + side and index(h["bone"], len(bones))
                and bones[h["bone"]]["name"] == "Cranium", "Unknown eye helper")
        verify_matrix(h["basis"])
        verify_matrix(h["parent_inverse"])
    require(type(objects) is list and len(objects) == 2164, "Object inventory")
    deform = {i for i, b in enumerate(bones) if b["deform"]}
    used, rigid, eyes, counts = set(), set(), Counter(), Counter()
    at = vertices = influences = 0
    previous = ""
    for obj in objects:
        require(type(obj) is dict and type(obj.get("kind")) is str
                and obj.keys() == OBJECT_FIELDS.get(obj["kind"]), "Unknown object fields")
        kind, name = obj["kind"], obj["name"]
        require(valid_name(name) and previous < name, "Unknown or duplicate object")
        previous = name
        counts[kind] += 1
        if kind == "rigid":
            bone = obj["bone"]
            require(index(bone, len(bones)) and bone in deform and bones[bone]["name"] == name,
                    "Missing rigid bone")
            verify_matrix(obj["parent_inverse"])
            rigid.add(bone)
        elif kind == "via_helper":
            require(index(obj["helper"], len(helpers)), "Unknown eye attachment")
            eyes[obj["helper"]] += 1
        elif kind == "indirect":
            refs = obj["references"]
            require(type(refs) is list and len(refs) == 7
                    and all(index(i, len(objects)) and type(objects[i]) is dict
                            and objects[i].get("kind") in ("weighted", "rigid", "via_helper")
                            for i in refs) and sorted(set(refs)) == refs, "Unknown lid attachment")
        else:
            require(type(obj["offset"]) is int and obj["offset"] == at, "Unexpected weight offset")
            at = check_rows(data, at, obj["vertices"], obj["influences"], deform, used)
            vertices += obj["vertices"]
            influences += obj["influences"]
    require(at == len(data), "Unconsumed weight bytes")
    require(counts == OBJECT_KINDS and eyes == {0: 11, 1: 11} and rigid == deform,
            "Incomplete rest binding")
    require((vertices, influences, len(used)) == (2_421_607, 9_910_077, 180), "Unexpected skin rows")
    return dict(bones=len(bones), deform=len(deform), objects=len(objects), bindings=dict(counts),
                weighted_vertices=vertices, influences=influences, weighted_bones=len(used))


def inflate(data, limit):
    reader = zlib.decompressobj()
    try:
        raw = reader.decompress(data, limit + 1)
    except zlib.error:
        raise ValueError("Damaged compressed rig") from None
    require(len(raw) == limit and reader.eof and not reader.unused_data and not reader.unconsumed_tail,
            "Incomplete, oversized or appended compressed rig")
    return raw


def check_pack(path):
    """Accept only the reviewed compressed artifact, then independently audit every row."""
    with Path(path).open("rb") as stream:
        packed = stream.read(PACK_BYTES + 1)
    require(len(packed) == PACK_BYTES and hashlib.sha256(packed).hexdigest() == PACK_SHA256,
            "Unrecognised compressed rest pack")
    raw = inflate(packed, RAW_BYTES)
    require(hashlib.sha256(raw).hexdigest() == RAW_SHA256, "Changed rest records")
    require(struct.unpack_from("<4sI", raw) == (b"HGR1", HEADER_BYTES), "Unexpected HGR1 header")
    encoded = raw[8:8 + HEADER_BYTES]
    header = json.loads(encoded)
    require(canonical(header) == encoded, "Non-canonical JSON")
    return check_bindings(header, memoryview(raw)[8 + HEADER_BYTES:])


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("Usage: python tools/rig/rest_verify.py rest.hgrz")
    print(json.dumps(check_pack(sys.argv[1]), sort_keys=True))
