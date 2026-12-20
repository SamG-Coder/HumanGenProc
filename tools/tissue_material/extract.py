"""Sample the frozen tissue shaders on point-domain attributes, without rendering."""
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import sys

import bl_animation
import bpy
import numpy as np

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / ".local/tissue"


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def column(mesh, name, width):
    attr = mesh.attributes.get(name)
    if not attr:
        return np.zeros((len(mesh.vertices), width), dtype="<f4")
    if attr.domain != "POINT":
        raise ValueError(f"Unexpected {name} domain")
    v = np.empty((len(mesh.vertices), width), dtype="<f4")
    attr.data.foreach_get("vector" if width == 3 else "value", v.ravel())
    return v


def sample(material, blocks):
    shader = material.node_tree.nodes["Principled BSDF"]
    base = shader.inputs["Base Color"]
    count = sum(len(v) for _, v in blocks)
    if not base.is_linked:
        return np.tile(base.default_value[:3], (count, 1))

    mesh = bpy.data.meshes.new("Tissue samples")
    mesh.vertices.add(count)
    for name, width, bounds in [("Rest grain", 3, slice(3)), ("Insertion blend", 1, slice(3, 4))]:
        field = mesh.attributes.new(name, "FLOAT_VECTOR" if width == 3 else "FLOAT", "POINT")
        field.data.foreach_set("vector" if width == 3 else "value",
                               np.concatenate([v[:, bounds] for _, v in blocks]).ravel())
    mesh.update()
    obj = bpy.data.objects.new("Tissue samples", mesh)
    bpy.context.scene.collection.objects.link(obj)
    group = bpy.data.node_groups.new("Sample tissue", "GeometryNodeTree")
    for direction in ("INPUT", "OUTPUT"):
        group.interface.new_socket(name="Geometry", in_out=direction, socket_type="NodeSocketGeometry")
    create, link = group.nodes.new, group.links.new

    def clone(output):
        src = output.node
        if src.type == "ATTRIBUTE":
            node = create("GeometryNodeInputNamedAttribute")
            node.data_type = "FLOAT_VECTOR" if output.name == "Vector" else "FLOAT"
            node.inputs["Name"].default_value = src.attribute_name
            return node.outputs[0]
        if src.type not in ("TEX_NOISE", "VALTORGB", "MIX_RGB"):
            raise ValueError(src.type)
        node = create(src.bl_idname)
        for prop in ("blend_type", "use_clamp", "noise_dimensions", "noise_type", "normalize"):
            if hasattr(src, prop):
                setattr(node, prop, getattr(src, prop))
        if src.type == "VALTORGB":
            node.color_ramp.interpolation = src.color_ramp.interpolation
            for a, b in zip(src.color_ramp.elements, node.color_ramp.elements, strict=True):
                b.position, b.color = a.position, a.color
        for a, b in zip(src.inputs, node.inputs, strict=True):
            if a.is_linked:
                link(clone(a.links[0].from_socket), b)
            elif a.enabled:
                b.default_value = a.default_value
        return node.outputs[output.identifier]

    store = create("GeometryNodeStoreNamedAttribute")
    store.domain = "POINT"
    store.data_type = "FLOAT_VECTOR"
    store.inputs["Name"].default_value = "Tissue RGB"
    link(create("NodeGroupInput").outputs[0], store.inputs["Geometry"])
    link(clone(base.links[0].from_socket), store.inputs["Value"])
    link(store.outputs[0], create("NodeGroupOutput").inputs[0])
    obj.modifiers.new("Sample", "NODES").node_group = group
    bpy.context.view_layer.update()
    result = obj.evaluated_get(bpy.context.evaluated_depsgraph_get()).data
    if len(result.vertices) != count or "Tissue RGB" not in result.attributes:
        raise ValueError(material.name)
    rgb = column(result, "Tissue RGB", 3)
    bpy.data.objects.remove(obj, do_unlink=True)
    bpy.data.meshes.remove(mesh)
    bpy.data.node_groups.remove(group)
    return rgb


def main(source, mode='attributes'):
    if mode not in ('attributes','render'):
        raise ValueError(mode)
    path = ROOT / ".local/assembly/manifest.json"
    if sha(path) != "2dd71cced6cf3a290a1811c14e5ecb59987b24a6699c2244ec39f8f57289c573":
        raise ValueError("Unexpected manifest")
    manifest = json.loads(path.read_bytes())
    if sha(source) != manifest["source_sha256"]:
        raise ValueError("Unexpected Blender file")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    print(bl_animation.subdivision_budget())
    bpy.context.scene.frame_set(240)
    if mode == "render":
        path = ROOT / ".local/quality_mesh/render.json"
        if sha(path) != "6d0e0d009800787c6d808f80dd470d1eb17a773ffae17541c8e96198f36e7eb5":
            raise ValueError("Unexpected render manifest")
        records = json.loads(path.read_bytes())["meshes"]
        if sorted(records, key=lambda m: m["index"]) != records or len(records) != 457:
            raise ValueError("Unexpected render ordering")
        for record in records:
            mod = bpy.context.scene.objects[record["name"]].modifiers[-1]
            if mod.type != "SUBSURF" or mod.show_viewport or mod.render_levels != 1:
                raise ValueError(record["name"])
            mod.levels = mod.render_levels
            mod.show_viewport = True
        bpy.context.view_layer.update()
    else:
        records = manifest["meshes"]
    graph = bpy.context.evaluated_depsgraph_get()
    offset, groups = 0, defaultdict(list)
    for record in records:
        mesh = bpy.context.scene.objects[record["name"]].evaluated_get(graph).data
        if len(mesh.vertices) != record["vertices"] or [m.name if m else None for m in mesh.materials] != record["materials"]:
            raise ValueError(record["name"])
        attributes = None
        for name in record["materials"]:
            if name and (name == "Ivory" or name.startswith("Tissue   |   ")):
                if attributes is None:
                    attributes = np.column_stack((column(mesh, "Rest grain", 3), column(mesh, "Insertion blend", 1)))
                groups[name].append((offset, attributes))
            offset += len(mesh.vertices)
    out = np.zeros((offset, 3), dtype="u1")
    report = {}
    for name, blocks in sorted(groups.items()):
        material = bpy.data.materials[name]
        rgb = sample(material, blocks)
        if not np.all(np.isfinite(rgb)) or rgb.min() < 0 or rgb.max() > 1:
            raise ValueError(name)
        j = 0
        for start, v in blocks:
            out[start:start+len(v)] = np.rint(rgb[j:j+len(v)] * 255).astype("u1")
            j += len(v)
        bsdf = material.node_tree.nodes["Principled BSDF"]
        report[name] = dict(slots=len(blocks), samples=j, mean=rgb.mean(axis=0, dtype=np.float64).tolist(),
                            roughness=bsdf.inputs["Roughness"].default_value,
                            coat=bsdf.inputs["Coat Weight"].default_value,
                            subsurface=bsdf.inputs["Subsurface Weight"].default_value)
        print(name, j, report[name]["mean"], flush=True)
    if sha(source) != manifest["source_sha256"]:
        raise ValueError("Source changed")
    OUT.mkdir(exist_ok=True)
    binary = OUT / f"{mode}.bin"
    out.tofile(binary)
    result = dict(sha256=sha(binary), size=out.nbytes, materials=report)
    print(result["sha256"], out.nbytes)
    (OUT / f"{mode}.json").write_text(json.dumps(result, indent=2)+"\n", encoding="utf8")


if __name__ == "__main__":
    main(Path(sys.argv[1]), *sys.argv[2:])
