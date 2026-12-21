"""BlenderCLI extractor for the HGR1 rest hierarchy and source vertex bindings.

Use the original static skeleton and the frozen, rest-mode Groom assembly.
Never sample the timeline, evaluate a pose or serialize a scene data block.
"""
from array import array
import csv
import hashlib
import json
import math
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory
import zlib

import bpy

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE))
from rest_verify import bones_text, canonical, check_pack, require, verify_bones


SOURCE = "0a38d01bba09cedd66b882e7365c0e50d1815e308e980847f47f19e5abddf65d"
IDENTITY = [float(i % 5 == 0) for i in range(16)]


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def matrix(value):
    return [x for row in value for x in row]


def load(path, expected):
    require(digest(path) == expected, "Unknown Blender input")
    bpy.ops.wm.open_mainfile(filepath=str(path), use_scripts=False, load_ui=False)
    scene = bpy.context.scene
    rig, = (obj for obj in scene.objects if obj.type == "ARMATURE")
    require(not rig.parent and matrix(rig.matrix_world) == IDENTITY
            and abs(scene.unit_settings.scale_length - 0.001) < 1e-9, "Unexpected armature space")
    return scene, rig


def axes(rig):
    # Use only the existing static axis IDs and classification for ordering.
    # All numeric data comes from the original Bone rest records.
    with (ROOT / "research/reference/PSN511-motion/checks/nodes.csv").open(encoding="utf8") as f:
        order = {row["name"]: row["kind"] for row in csv.DictReader(f)}
    require(len(order) == 486 and len(rig.data.bones) == 532, "Unknown armature")
    extra = sorted(set(rig.data.bones.keys()) - order.keys())
    require(len(extra) == 46, "Missing original rest axis")
    order.update((name, "helper" if name == "Motion references" else "control") for name in extra)
    ids = {name: i for i, name in enumerate(order)}
    bones = []
    for name, kind in order.items():
        b = rig.data.bones[name]
        require(b.inherit_scale == "FULL" and b.use_inherit_rotation and b.use_local_location
                and not b.use_connect and not b.use_relative_parent, "Unsupported rest inheritance")
        bones.append(dict(name=name, kind=kind, parent=ids[b.parent.name] if b.parent else None,
                          deform=b.use_deform, head=list(b.head_local), tail=list(b.tail_local),
                          matrix=matrix(b.matrix_local)))
    return bones


def rigid_bind(obj, rig):
    require(obj.parent == rig and obj.parent_type == "BONE" and obj.parent_bone == obj.name
            and matrix(obj.matrix_basis) == IDENTITY, "Unexpected rigid attachment")
    return matrix(obj.matrix_parent_inverse)


def source_skeleton(path):
    scene, rig = load(path, SOURCE)
    bones = axes(rig)
    require(not any(b["deform"] for b in bones), "Original deform flags changed")
    # Groom enables the 218 rigid axes for use by soft-tissue vertex groups.
    for bone in bones:
        bone["deform"] = bone["kind"] == "mesh"
    verify_bones(bones)
    parents = {b["name"]: rigid_bind(scene.objects[b["name"]], rig)
               for b in bones if b["deform"]}
    return bones, parents


def weights(stream, obj, ids):
    active = {g.index: ids[g.name] for g in obj.vertex_groups if g.name in ids}
    offsets = array("I", [0])
    joints = array("H")
    values = array("f")
    require(sys.byteorder == "little" and (offsets.itemsize, joints.itemsize, values.itemsize)
            == (4, 2, 4), "The HGR1 writer needs little-endian u32/u16/f32")
    for vertex in obj.data.vertices:
        total = 0.
        for g in vertex.groups:
            index = active.get(g.group)
            if index is None:
                continue
            weight = g.weight
            require(math.isfinite(weight) and weight >= 0, "Non-finite or negative weight")
            if weight > 0:
                joints.append(index)
                values.append(weight)
                total += weight
        require(abs(total - 1.) <= 1e-4, "Non-unit deform weights")
        offsets.append(len(values))
    at = stream.tell()
    for column in (offsets, joints, values):
        column.tofile(stream)
    return dict(offset=at, vertices=len(offsets) - 1, influences=len(values))


def objects(scene, rig, bones, parents, stream):
    require(rig.data.pose_position == "REST" and axes(rig) == bones, "Changed rest skeleton")
    ids = {b["name"]: i for i, b in enumerate(bones) if b["deform"]}
    helpers = []
    for name in ("Globe.L", "Globe.R"):
        eye = scene.objects[name]
        require(eye.type == "EMPTY" and eye.parent == rig and eye.parent_type == "BONE"
                and eye.parent_bone == "Cranium" and
                matrix(eye.matrix_basis.to_3x3()) == [1., 0., 0., 0., 1., 0., 0., 0., 1.],
                "Unexpected eye helper attachment")
        helpers.append(dict(name=name, bone=ids["Cranium"], basis=matrix(eye.matrix_basis),
                            parent_inverse=matrix(eye.matrix_parent_inverse)))
    meshes = {}
    for layer, count in json.loads(scene["counts"]).items():
        collection = scene.collection.children[layer]
        require(len(collection.all_objects) == count, "Changed mesh collection")
        for obj in collection.all_objects:
            require(obj.name not in meshes and obj.type == "MESH", "Duplicate or non-mesh entry")
            meshes[obj.name] = obj
    names = {name: i for i, name in enumerate(sorted(meshes))}
    rows = []
    for name in names:
        obj = meshes[name]
        require(matrix(obj.matrix_basis) == IDENTITY, "Unexpected object basis")
        modifiers = [m for m in obj.modifiers if m.type == "ARMATURE"]
        if modifiers:
            mod, = modifiers
            require(not obj.parent and mod.object == rig and mod.use_vertex_groups
                    and not mod.use_bone_envelopes and not mod.vertex_group
                    and mod.use_deform_preserve_volume and mod.show_render and mod.show_viewport,
                    "Unexpected deform modifier")
            row = dict(kind="weighted", **weights(stream, obj, ids))
        elif name in parents:
            require(rigid_bind(obj, rig) == parents[name], "Changed original rigid bind")
            row = dict(kind="rigid", bone=ids[name], parent_inverse=parents[name])
        elif obj.parent:
            require(obj.parent_type == "OBJECT" and matrix(obj.matrix_parent_inverse) == IDENTITY,
                    "Unexpected helper parent")
            row = dict(kind="via_helper", helper=("Globe.L", "Globe.R").index(obj.parent.name))
        else:
            # Preserve only the mesh IDs, never executable node graphs.
            refs = sorted({names[node.inputs["Object"].default_value.name] for m in obj.modifiers
                           if m.type == "NODES" and m.show_render and m.show_viewport
                           for node in m.node_group.nodes if node.type == "OBJECT_INFO"
                           and node.inputs["Object"].default_value})
            require(refs, "Object has no known binding")
            row = dict(kind="indirect", references=refs)
        rows.append(dict(name=name, **row))
    return dict(bones=bones, helpers=helpers, objects=rows)


def write_pack(header, weights_path, path):
    metadata = canonical(header)
    compressor = zlib.compressobj(level=9)
    with path.open("xb") as output, weights_path.open("rb") as stream:
        output.write(compressor.compress(struct.pack("<4sI", b"HGR1", len(metadata)) + metadata))
        for chunk in iter(lambda: stream.read(1 << 20), b""):
            output.write(compressor.compress(chunk))
        output.write(compressor.flush())


def main(source, groom, out):
    require(out.is_relative_to((ROOT / ".local").resolve()), "Choose an ignored local output")
    pin = json.loads((HERE.parent / "reference/baseline.json").read_bytes())["inputs"]["Groom.blend"]
    bones, parents = source_skeleton(source)
    scene, rig = load(groom, pin)
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=out) as tmp:
        work = Path(tmp)
        with (work / "weights").open("xb") as stream:
            header = objects(scene, rig, bones, parents, stream)
        require(digest(source) == SOURCE and digest(groom) == pin, "Input changed during extraction")
        pack = work / "rest.hgrz"
        write_pack(header, work / "weights", pack)
        print(check_pack(pack), flush=True)
        (work / "bones.json").write_bytes(bones_text(bones))
        for name in ("rest.hgrz", "bones.json"):
            target = out / name
            if target.exists():
                require(not target.is_symlink() and digest(target) == digest(work / name),
                        "Output already exists with different content")
            else:
                (work / name).rename(target)


if __name__ == "__main__":
    main(*(Path(arg).resolve() for arg in sys.argv[1:]))
