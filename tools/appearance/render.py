"""Local Cycles comparison with the same framing as the orthographic WebGPU view."""
import hashlib
import json
import math
from pathlib import Path
import sys

import bpy
import bl_animation

ROOT = Path(__file__).resolve().parents[2]
VIEW = {"head": (1598, 7), "body": (865, 1)}
OUTPUT = ROOT / ".local/appearance"


def require(value, reason):
    if not value:
        raise RuntimeError(reason)


def fingerprint(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def guard(scene):
    # An opaque foreground rectangle, beyond the nearest model surface.
    # Orthographic front camera only. Never save this working scene.
    mesh = bpy.data.meshes.new("Protected range")
    mesh.from_pydata([(-250, -600, 520), (250, -600, 520),
                      (250, -600, 1100), (-250, -600, 1100)], [], [(0, 1, 2, 3)])
    mesh.update()
    obj = bpy.data.objects.new("Mandatory coverage", mesh)
    scene.collection.objects.link(obj)
    material = bpy.data.materials.new("Opaque guard")
    nodes = material.node_tree.nodes
    nodes.clear()
    light = nodes.new("ShaderNodeEmission")
    light.inputs["Color"].default_value = (0., 0.10224, 1., 1.)
    output = nodes.new("ShaderNodeOutputMaterial")
    material.node_tree.links.new(light.outputs[0], output.inputs["Surface"])
    mesh.materials.append(material)
    for flag in ("visible_diffuse", "visible_glossy", "visible_transmission", "visible_shadow", "visible_volume_scatter"):
        setattr(obj, flag, False)
    bpy.context.view_layer.update()
    require(obj.visible_camera and obj.visible_get() and not obj.hide_render, "Guard not active")


def main(source, view):
    pin = json.loads((ROOT / "tools/reference/baseline.json").read_bytes())
    inputs = pin["inputs"]
    require(fingerprint(source) == inputs["Groom.blend"], "Wrong source model")
    mapping = source.with_name("hair-eyes.json")
    regions = source.parent / "strand-data/regions.json"
    require(fingerprint(mapping) == inputs[mapping.name], "Wrong anatomy reference")
    require(fingerprint(regions) == inputs[regions.name], "Wrong groom reference")
    elevation, zoom = VIEW[view]
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    print(bl_animation.subdivision_budget(), flush=True)
    scene = bpy.context.scene
    scene.frame_set(240)
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    require(rig.data.pose_position == "REST" and rig["Body fat percent"] == 12, "Wrong state")
    camera = scene.camera
    camera.animation_data_clear()
    camera.data.animation_data_clear()
    camera.constraints.clear()
    camera.data.type = "ORTHO"
    camera.data.sensor_fit = "HORIZONTAL"
    camera.data.dof.use_dof = False
    camera.data.ortho_scale = 2000 * (1100 / 1200) / (0.99 * zoom)
    camera.location = (0, -1295, elevation)
    camera.rotation_euler = (math.pi / 2, 0, 0)
    require(camera.parent is None and camera.data.shift_x == camera.data.shift_y == 0, "Unexpected offset")
    scene.render.use_compositing = False
    scene.render.use_sequencer = False
    scene.render.use_border = False
    scene.render.resolution_x, scene.render.resolution_y = 1100, 1200
    scene.render.resolution_percentage = 100
    scene.render.pixel_aspect_x = scene.render.pixel_aspect_y = 1
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGB"
    scene.cycles.samples = 64
    scene.cycles.use_denoising = True
    bpy.context.view_layer.update()
    graph = bpy.context.evaluated_depsgraph_get()
    rows = json.loads(mapping.read_bytes())["rows"]
    for name, (_, nv, nf, slots) in rows.items():
        obj = scene.objects[name]
        mesh = obj.evaluated_get(graph).data
        require(obj.visible_get() and obj.visible_camera and not obj.hide_render, name)
        require((len(mesh.vertices), len(mesh.polygons)) == (nv, nf), name)
        require([m.name if m else None for m in mesh.materials] == slots, name)
    for name, record in json.loads(regions.read_bytes()).items():
        obj = scene.objects["Hair | " + name]
        require(obj.visible_get() and obj.visible_camera and not obj.hide_render, name)
        require(len(obj.evaluated_get(graph).data.curves) == record["active"], name)
    skin = scene.objects["Skin   |   Outer surface"].evaluated_get(graph)
    require(skin.data.materials[1].name == "Privacy | opaque", "Missing Blender coverage")
    for vertex in skin.data.vertices[:8]:
        x, y, z = skin.matrix_world @ vertex.co
        require(abs(x) < 238 and abs(y) < 240 and 520 < z < 1100, "Guard bounds")
    if view == "body":
        guard(scene)
    else:
        require(elevation - 1000 / (0.99 * zoom) > 1450, "Crop must remain head only")
    OUTPUT.mkdir(parents=True, exist_ok=True)
    lights = {
        o.name: {
            "type": o.data.type, "shape": o.data.shape, "position_mm": list(o.matrix_world.translation),
            "axis": list(-o.matrix_world.col[2].xyz), "size_mm": o.data.size,
            "size_y_mm": o.data.size_y, "colour": list(o.data.color), "energy": o.data.energy,
        } for o in scene.objects if o.type == "LIGHT" and o.visible_get() and not o.hide_render
    }
    (OUTPUT / "lights.json").write_text(json.dumps(lights, indent=2, sort_keys=True) + "\n",
                                        encoding="utf8", newline="\n")
    image = OUTPUT / f"cycles-{view}.png"
    scene.render.filepath = str(image)
    print("Rendering", view, len(rows), scene.render.engine, scene.cycles.device, flush=True)
    bpy.ops.render.render(write_still=True)
    require(fingerprint(source) == inputs["Groom.blend"], "Source changed")
    print(view, fingerprint(image), flush=True)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(), sys.argv[2])
