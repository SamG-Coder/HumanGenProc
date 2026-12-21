"""Build a rest-only GLB from the verified rig extraction, using the standard library.

    python tools/rig/alpha_glb.py .local/rig-rest/bones.json .local/rig-rest/rig.glb

The first 486 joints retain their archived line guides. The remaining 46
are joints only. No anatomical meshes, expressions, motion or skin weights
from the body are inputs to this writer. Only guide endpoints get weights.
"""

import argparse
import csv
from hashlib import sha256
import json
import math
from pathlib import Path
import struct

if __package__:
    from .rest_verify import BONES_SHA256, require, verify_bones
else:
    from rest_verify import BONES_SHA256, require, verify_bones

ROOT = Path(__file__).resolve().parents[2]
ARCHIVE = ROOT / "research/reference/PSN511-motion/checks/nodes.csv"
GUIDES = 486
BONES = 532
IDENTITY = ((1., 0., 0.), (0., 1., 0.), (0., 0., 1.), (0., 0., 0.))


def _dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def _cross(a, b):
    return (a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0])


def _unit(v):
    length = math.hypot(*v)
    require(length > 1e-10, "Degenerate joint basis")
    return tuple(x / length for x in v)


def _basis(vector):
    x, y, z = vector
    return x, z, -y


def _point(mm):
    return tuple(x / 1000 for x in _basis(mm))


def _frame(bone):
    """Return three unit basis columns and the head in glTF world space.

    The source stores floats from Blender's armature-space matrix_local.
    Keep the exact head-to-tail direction. Re-orthogonalise the transverse
    axes using both recorded columns, preserving the twist about that shaft.
    A head and tail alone cannot distinguish two bones with different roll.
    """
    m, head, tail = bone["matrix"], bone["head"], bone["tail"]
    x, y, z = (m[i:12:4] for i in range(3))
    axis = _unit(tuple(t - h for h, t in zip(head, tail)))
    require(math.dist(axis, y) < .0001, "Unexpected shaft direction")
    tangent = tuple(a + b for a, b in zip(x, _cross(axis, z)))
    normal = _unit(_cross(tangent, axis))
    # Convert the armature basis once. The local +Y still runs along a bone.
    return _basis(_cross(axis, normal)), _basis(axis), _basis(normal), _point(head)


def _relative(parent, child):
    """Column-major rigid matrix inverse(parent) * child."""
    result = []
    for i, column in enumerate(child):
        if i == 3:
            column = tuple(a - b for a, b in zip(column, parent[3]))
        result.extend(_dot(axis, column) for axis in parent[:3])
        result.append(int(i == 3))
    return result


def _validate(bones):
    verify_bones(bones)
    with ARCHIVE.open(encoding="utf-8", newline="") as stream:
        archive = list(csv.DictReader(stream))
    require(len(archive) == GUIDES, "Unexpected guide count")
    for source, bone in zip(archive, bones):
        parent = bone["parent"]
        parent_name = "" if parent is None else bones[parent]["name"]
        require((bone["name"], bone["kind"], parent_name) ==
                (source["name"], source["kind"], source["parent"]), "Archived joint mismatch")
        for end in ("head", "tail"):
            point = [float(source[f"{end}_{axis}_mm"]) for axis in "xyz"]
            require(math.dist(point, bone[end]) < .0001, "Archived endpoint mismatch")


def _encode(model, binary):
    document = json.dumps(model, separators=(",", ":"), allow_nan=False).encode("utf-8")
    document += b" " * (-len(document) % 4)
    size = 28 + len(document) + len(binary)
    return (struct.pack("<4sIII4s", b"glTF", 2, size, len(document), b"JSON") + document
            + struct.pack("<I4s", len(binary), b"BIN\0") + binary)


def _build(bones, guide_count):
    """Serialize a hierarchy with one rigid line per archived reference."""
    frames = [_frame(bone) for bone in bones]
    root = len(bones)
    nodes = []
    children = [[] for _ in range(root + 1)]
    positions, joints, weights, inverse = (bytearray() for _ in range(4))
    for i, (bone, frame) in enumerate(zip(bones, frames)):
        parent = bone["parent"]
        children[root if parent is None else parent].append(i)
        local = _relative(IDENTITY if parent is None else frames[parent], frame)
        # Importers often infer display lengths from the nearest child. The
        # explicit length also preserves the true endpoint of leaf controls.
        length = math.dist(bone["head"], bone["tail"]) / 1000
        nodes.append({
            "name": bone["name"], "matrix": local,
            "extras": {"kind": bone["kind"], "deform": bone["deform"], "length_m": length}
        })
        inverse.extend(struct.pack("<16f", *_relative(frame, IDENTITY)))
        if i < guide_count:
            for key in ("head", "tail"):
                positions.extend(struct.pack("<3f", *_point(bone[key])))
                joints.extend(struct.pack("<4H", i, 0, 0, 0))
                weights.extend(struct.pack("<4f", 1, 0, 0, 0))
    # A non-joint common ancestor keeps all three independent roots in one skin.
    nodes.append({"name": "PSN511 rest rig"})
    for node, ids in zip(nodes, children):
        if ids:
            node["children"] = ids
    nodes.append({"name": "Rest axes", "mesh": 0, "skin": 0})

    binary = bytearray()
    views, accessors = [], []
    for i, (data, component, shape) in enumerate((
        (positions, 5126, "VEC3"), (joints, 5123, "VEC4"),
        (weights, 5126, "VEC4"), (inverse, 5126, "MAT4"),
    )):
        view = {"buffer": 0, "byteOffset": len(binary), "byteLength": len(data)}
        if i < 3:
            view["target"] = 34962
        views.append(view)
        binary.extend(data)
        accessors.append({"bufferView": i, "componentType": component, "type": shape,
                          "count": root if i == 3 else 2 * guide_count})
    axes = list(zip(*struct.iter_unpack("<3f", positions)))
    accessors[0].update(min=list(map(min, axes)), max=list(map(max, axes)))
    model = {
        "asset": {
            "version": "2.0", "generator": "HumanGenProc",
            "copyright": ("PSN511 reconstruction after Cessford et al. "
                          "https://doi.org/10.1080/00665983.2022.2090675 "
                          "(https://creativecommons.org/licenses/by/4.0/)"),
            "extras": {
                "scope": ("Rest hierarchy and weighted line guides only. "
                          "No anatomical surfaces, animation, drivers or body weights."),
                "jointAxis": "+Y", "lengthUnit": "metre",
            },
        },
        "scene": 0, "scenes": [{"nodes": [root, root + 1]}], "nodes": nodes,
        "skins": [{"name": "PSN511 rest hierarchy", "skeleton": root, "joints": list(range(root)),
                   "inverseBindMatrices": 3}],
        "meshes": [{"name": "Rest axes", "primitives": [{
            "mode": 1, "attributes": {"POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2}
        }]}],
        "buffers": [{"byteLength": len(binary)}], "bufferViews": views, "accessors": accessors,
    }
    return _encode(model, binary)


def build(source):
    raw = source.read_bytes()
    require(sha256(raw).hexdigest() == BONES_SHA256, "Unverified rest rig extraction")
    bones = json.loads(raw)
    _validate(bones)
    return _build(bones, GUIDES)


def write(source, destination):
    path = destination.resolve()
    require(path.is_relative_to((ROOT / ".local").resolve()) and path.suffix == ".glb",
            "Choose a new GLB under .local")
    data = build(source)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("xb") as stream:
        stream.write(data)
    print(f"{BONES} joints, {GUIDES} line guides, {len(data)} bytes")
    print("SHA-256", sha256(data).hexdigest())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    write(args.source, args.destination)
