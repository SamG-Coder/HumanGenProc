"""Independent GLB checks, plus an optional BlenderCLI import test.

    python -m unittest discover -s tools/rig -p test_alpha_glb.py
    blender.exe tools/rig/test_alpha_glb.py .local/rig-rest/bones.json .local/rig-rest/rig.glb

The import test touches only newly imported objects in memory and saves nothing.
"""
import json
import math
from pathlib import Path
import struct
import sys
import unittest

if __package__:
    from . import alpha_glb as writer
else:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import alpha_glb as writer


def _multiply(a, b):
    """Multiply column-major 4x4 matrices without the writer's rigid shortcut."""
    return [sum(a[r + 4 * k] * b[k + 4 * c] for k in range(4))
            for c in range(4) for r in range(4)]


def _fixture():
    # Two equal shaft directions, but the child has a quarter turn of roll.
    # The helper has a separate root and must not acquire a guide.
    plain = [1., 0., 0., 0., 1., 0., 0., 0., 1.]
    rolled = [0., 0., 1., 0., 1., 0., -1., 0., 0.]
    bones = []
    for name, kind, parent, origin, rotation in (
        ("Base", "joint", None, [2., 4., 7.], plain),
        ("Rolled", "mesh", 0, [7., 14., 3.], rolled),
        ("Helper", "helper", None, [0., 0., 0.], plain),
    ):
        tail = [origin[0], origin[1] + 10., origin[2]]
        rows = [rotation[3*i:3*i + 3] + [origin[i]] for i in range(3)]
        bones.append(dict(name=name, kind=kind, parent=parent, deform=kind == "mesh",
                          head=origin, tail=tail, matrix=sum(rows, []) + [0., 0., 0., 1.]))
    return bones


class AlphaRigTests(unittest.TestCase):
    def _check(self, blob, bones, guides):
        magic, version, size, n, tag = struct.unpack_from("<4sIII4s", blob)
        self.assertEqual((magic, version, size, n % 4, tag), (b"glTF", 2, len(blob), 0, b"JSON"))
        doc = json.loads(blob[20:20+n])
        length, tag = struct.unpack_from("<I4s", blob, 20+n)
        data = blob[28+n:]
        self.assertEqual((tag, length, length % 4), (b"BIN\0", len(data), 0))
        self.assertEqual(doc["buffers"], [{"byteLength": length}])
        self.assertFalse(doc.keys() & {"animations", "images", "textures", "materials", "cameras"})
        self.assertEqual(len(doc["meshes"]), 1)
        self.assertEqual(doc["meshes"][0]["primitives"], [{
            "attributes": {"POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2}, "mode": 1,
        }])
        nodes, count = doc["nodes"], len(bones)
        self.assertEqual(len(nodes), count + 2)
        self.assertEqual(doc["scenes"][doc["scene"]]["nodes"], [count, count + 1])
        skin, = doc["skins"]
        self.assertEqual(skin["skeleton"], count)
        self.assertEqual(skin["joints"], list(range(count)))
        self.assertEqual(skin["inverseBindMatrices"], 3)
        roots = [i for i, b in enumerate(bones) if b["parent"] is None]
        self.assertEqual(nodes[count]["children"], roots)

        arrays = []
        offset = 0
        for i, (fmt, component, shape) in enumerate((
            ("<3f", 5126, "VEC3"), ("<4H", 5123, "VEC4"),
            ("<4f", 5126, "VEC4"), ("<16f", 5126, "MAT4"),
        )):
            accessor = doc["accessors"][i]
            view = doc["bufferViews"][accessor["bufferView"]]
            num = count if i == 3 else guides * 2
            self.assertEqual((accessor["componentType"], accessor["type"], accessor["count"]),
                             (component, shape, num))
            self.assertEqual((view["buffer"], view["byteOffset"], view["byteLength"]),
                             (0, offset, num * struct.calcsize(fmt)))
            end = offset + view["byteLength"]
            arrays.append(list(struct.iter_unpack(fmt, data[offset:end])))
            offset = end
        self.assertEqual(offset, len(data))
        points, joints, weights, inverse = arrays
        for key, fn in [("min", min), ("max", max)]:
            self.assertEqual(doc["accessors"][0][key], list(map(fn, zip(*points))))

        world = []
        for i, b in enumerate(bones):
            node = nodes[i]
            self.assertEqual(node["name"], b["name"])
            self.assertEqual(node["extras"]["deform"], b["deform"])
            self.assertEqual(node["extras"]["kind"], b["kind"])
            children = [k for k, child in enumerate(bones) if child["parent"] == i]
            self.assertEqual(node.get("children", []), children)
            matrix = node["matrix"]
            if b["parent"] is not None:
                matrix = _multiply(world[b["parent"]], matrix)
            world.append(matrix)
            for j, v in enumerate(_multiply(matrix, inverse[i])):
                self.assertAlmostEqual(v, float(j % 5 == 0), delta=3e-7)
            # Check all axes, including roll, against the original row-major
            # Blender orientation. Its source float columns contain small drift.
            source = b["matrix"]
            for k in range(3):
                wanted = [source[k], source[k + 8], -source[k + 4]]
                self.assertLess(math.dist(matrix[4*k:4*k+3], wanted), .0002)
            for end, key in enumerate(("head", "tail")):
                x, y, z = b[key]
                target = [x / 1000, z / 1000, -y / 1000]
                distance = end * node["extras"]["length_m"]
                resolved = [matrix[12+k] + distance * matrix[4+k] for k in range(3)]
                self.assertLess(math.dist(resolved, target), 1e-11)
                if i < guides:
                    j = 2 * i + end
                    self.assertLess(math.dist(points[j], target), 2e-7)
                    self.assertEqual(joints[j], (i, 0, 0, 0))
                    self.assertEqual(weights[j], (1., 0., 0., 0.))

    def test_nonzero_roll_independent_roots_and_guides(self):
        bones = _fixture()
        self._check(writer._build(bones, 2), bones, 2)

    def test_degenerate_axis_rejected(self):
        bones = _fixture()
        bones[1]["tail"] = bones[1]["head"]
        with self.assertRaisesRegex(ValueError, "Degenerate"):
            writer._build(bones, 2)

    def test_unknown_source_rejected_before_serialisation(self):
        with self.assertRaisesRegex(ValueError, "Unverified"):
            writer.build(Path(__file__))

    def test_private_rig(self):
        source = writer.ROOT / ".local/rig-rest/bones.json"
        if not source.exists():
            self.skipTest("Private rest rig required")
        blob = writer.build(source)
        self.assertEqual(blob, writer.build(source))
        self._check(blob, json.loads(source.read_bytes()), 486)


def blender_import(source, path):
    """Verify hierarchy, orientations, display metadata and guide positions."""
    import bpy

    require = writer.require
    require(writer.build(source) == path.read_bytes(), "GLB differs from verified export")
    bones = json.loads(source.read_bytes())
    old = set(bpy.context.scene.objects)
    result = bpy.ops.import_scene.gltf(filepath=str(path.resolve()), bone_heuristic="BLENDER",
                                       guess_original_bind_pose=False, disable_bone_shape=True)
    require(result == {"FINISHED"}, "glTF import failed")
    added = set(bpy.context.scene.objects) - old
    require(len(added) == 2, "Unexpected imported objects")
    rig, = [obj for obj in added if obj.type == "ARMATURE"]
    guides, = [obj for obj in added if obj.type == "MESH"]
    require(len(rig.data.bones) == 532, "Imported bone count")
    require(len(guides.data.edges) == 486 and len(guides.data.polygons) == 0, "Guide geometry")
    require(len(guides.data.vertices) == 972, "Guide vertex count")
    max_head, max_tip, max_basis = 0., 0., 0.
    for b in bones:
        bone = rig.data.bones[b["name"]]
        parent = bones[b["parent"]]["name"] if b["parent"] is not None else None
        require((bone.parent.name if bone.parent else None) == parent, "Imported parent changed")
        require(bone["kind"] == b["kind"] and bone["deform"] == b["deform"], "Lost joint flags")
        head = [v * 1000 for v in bone.head_local]
        axis = bone.matrix_local
        # glTF has no display-length channel. Importers guess lengths from
        # children. Evaluate the exact recorded tip using the retained length.
        tip = [head[k] + 1000 * bone["length_m"] * axis[k][1] for k in range(3)]
        max_head = max(max_head, math.dist(head, b["head"]))
        max_tip = max(max_tip, math.dist(tip, b["tail"]))
        error = max(abs(axis[i][j] - b["matrix"][4*i+j]) for i in range(3) for j in range(3))
        max_basis = max(max_basis, error)
    evaluated = guides.evaluated_get(bpy.context.evaluated_depsgraph_get())
    ends = [b[k] for b in bones[:486] for k in ("head", "tail")]
    max_guide = max(math.dist([v * 1000 for v in (evaluated.matrix_world @ p.co)], expected)
                    for p, expected in zip(evaluated.data.vertices, ends))
    require(max(max_head, max_tip, max_guide) < .01 and max_basis < .0002,
            "Rest transform drift after import")
    print("532 joints, 486 guide lines. Max head, recorded tip, evaluated guide errors (mm)",
          max_head, max_tip, max_guide, "max basis coefficient error", max_basis)


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[2].endswith(".glb"):
        blender_import(Path(sys.argv[1]), Path(sys.argv[2]))
    else:
        unittest.main()
