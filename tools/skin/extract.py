"""Evaluate a copy of the active Blender skin shader on every original mesh point."""
import hashlib
import json
import sys
from pathlib import Path

import bpy
import bl_animation
import numpy as np

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / ".local/skin"


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def capture(obj, tree):
    group = bpy.data.node_groups.new("Sample shader on points", "GeometryNodeTree")
    for direction in ("INPUT", "OUTPUT"):
        group.interface.new_socket(name="Geometry", in_out=direction, socket_type="NodeSocketGeometry")
    create = group.nodes.new
    link = group.links.new
    geo = create("NodeGroupInput").outputs[0]
    cache = {}

    def copy_output(out):
        src = out.node
        if src.type == "ATTRIBUTE":
            node = create("GeometryNodeInputNamedAttribute")
            node.inputs["Name"].default_value = src.attribute_name
            node.data_type = "FLOAT_VECTOR" if out.name == "Vector" else "FLOAT"
            return node.outputs[0]
        if src.name not in cache:
            node = cache[src.name] = create(src.bl_idname)
            for prop in ("operation", "use_clamp", "noise_dimensions", "noise_type", "normalize",
                         "voronoi_dimensions", "feature", "distance"):
                if hasattr(src, prop):
                    setattr(node, prop, getattr(src, prop))
            if src.type == "VALUE":
                node.outputs[0].default_value = src.outputs[0].default_value
            if src.type == "VALTORGB":
                node.color_ramp.interpolation = src.color_ramp.interpolation
                for a, b in zip(src.color_ramp.elements, node.color_ramp.elements, strict=True):
                    b.position, b.color = a.position, a.color
            for a, b in zip(src.inputs, node.inputs, strict=True):
                if a.is_linked:
                    link(copy_output(a.links[0].from_socket), b)
                elif a.enabled:
                    b.default_value = a.default_value
        return cache[src.name].outputs[out.identifier]

    fields = {
        "grain": tree.nodes["Noise Texture"].outputs["Fac"],
        "fine": tree.nodes["Noise Texture.002"].outputs["Fac"],
        "medium": tree.nodes["Noise Texture.003"].outputs["Fac"],
        "pore": tree.nodes["Voronoi Texture"].outputs["Distance"],
        "micro": tree.nodes["Noise Texture.001"].outputs["Fac"],
    }
    bsdf = tree.nodes["Principled BSDF"]
    for name, key in (("rgb", "Base Color"), ("rough", "Roughness")):
        fields[name] = bsdf.inputs[key].links[0].from_socket
    for key, output in fields.items():
        store = create("GeometryNodeStoreNamedAttribute")
        store.domain = "POINT"
        store.data_type = "FLOAT_VECTOR" if key == "rgb" else "FLOAT"
        store.inputs["Name"].default_value = key
        link(geo, store.inputs["Geometry"])
        link(copy_output(output), store.inputs["Value"])
        geo = store.outputs["Geometry"]
    link(geo, create("NodeGroupOutput").inputs[0])
    obj.modifiers.new("Verify skin", "NODES").node_group = group
    bpy.context.view_layer.update()
    return cache


def main(source):
    pin = json.loads((ROOT / "tools/reference/baseline.json").read_bytes())
    if digest(source) != pin["inputs"]["Groom.blend"]:
        raise ValueError("Unexpected source")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    print(bl_animation.subdivision_budget())
    scene = bpy.context.scene
    scene.frame_set(240)
    obj = scene.objects["Skin   |   Outer surface"]

    def mesh():
        return obj.evaluated_get(bpy.context.evaluated_depsgraph_get()).data

    def attr(key, vector=False):
        a = mesh().attributes[key]
        if a.domain != "POINT" or len(a.data) != 134709:
            raise ValueError(key)
        v = np.empty((len(a.data), 3 if vector else 1), dtype="<f4")
        a.data.foreach_get("vector" if vector else "value", v.ravel())
        if not np.isfinite(v).all():
            raise ValueError(key)
        return v

    positions = attr("position", True)
    material = mesh().materials[2]
    if material.name != "Skin | reference-guided eye detail":
        raise ValueError("Unexpected material")
    nodes = capture(obj, material.node_tree)
    if not np.array_equal(positions, attr("position", True)):
        raise ValueError("Sampling changed skin coordinates")
    data = np.column_stack([attr("Vascular response"), attr("Pulse lag"),
                            attr("Orbital texture falloff"), attr("Rest grain", True),
                            *(attr(k) for k in ("grain", "fine", "medium", "pore", "micro"))])
    oracle = np.column_stack([attr("rgb", True), attr("rough")])
    rig = next(obj for obj in scene.objects if obj.type == "ARMATURE")
    for key, value in (("Skin perfusion", -0.8), ("Pulse amount", 0.1), ("Pulse bpm", 173.),
                       ("Oxygenated colour mix", 0.), ("Timing fps", 57.)):
        rig[key] = value
    rig.update_tag()
    scene.frame_set(240)
    tree = mesh().materials[2].node_tree
    for name in ("Value", "Value.001", "Value.002", "Value.003"):
        nodes[name].outputs[0].default_value = tree.nodes[name].outputs[0].default_value
    bpy.context.view_layer.update()
    alternative = np.column_stack([attr("rgb", True), attr("rough")])
    if not np.array_equal(positions, attr("position", True)) or np.array_equal(oracle, alternative):
        raise ValueError("Unexpected response to alternate controls")
    if digest(source) != pin["inputs"]["Groom.blend"]:
        raise ValueError("Source changed")
    OUT.mkdir(parents=True, exist_ok=True)
    for name, values in (("attributes", data), ("oracle", oracle), ("alternate", alternative)):
        path = OUT / (name + ".bin")
        path.write_bytes(values.tobytes())
        print(name, digest(path), values.min(axis=0), values.max(axis=0))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
