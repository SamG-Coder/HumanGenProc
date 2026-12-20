"""Write the complete frozen assembly to a private, versioned binary stream."""
import json
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

import bl_animation
import bpy
import numpy as np

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE.parent / "reference"))
from freeze import SKIN, digest, fingerprint, read_csv, values


def require(condition, message):
    if not condition:
        raise ValueError(message)


def world(xyz, matrix):
    result = xyz @ matrix[:3, :3].T + matrix[:3, 3]
    require(np.isfinite(result).all(), "Invalid world coordinate")
    return result


def write(stream, *arrays):
    for a in arrays:
        require(a.dtype.str in ("<f4", "<i4"), "Unexpected scalar type")
        if a.dtype.str == "<i4":
            require((a >= 0).all(), "Negative index")
        stream.write(np.ascontiguousarray(a))


def mesh_record(stream, obj, entry):
    mesh = obj.data
    xyz = values(mesh.vertices, "co", 3)
    mat = np.array(obj.matrix_world, dtype="<f4")
    loops = values(mesh.loops, "vertex_index", dtype="<i4")
    starts = values(mesh.polygons, "loop_start", dtype="<i4")
    slots = values(mesh.polygons, "material_index", dtype="<i4")
    require(fingerprint(xyz, mat, loops, starts, slots) == entry["geometry_sha256"], obj.name)
    layer, nv, npoly, materials = entry["inventory"]
    require(nv == len(xyz) and npoly == len(slots), obj.name)
    require(materials == [m.name if m else None for m in mesh.materials], obj.name)
    require(all(0 <= i < len(materials) and materials[i] for i in np.unique(slots)), obj.name)
    mesh.calc_loop_triangles()
    triangles = values(mesh.loop_triangles, "vertices", 3, "<i4")
    polygons = values(mesh.loop_triangles, "polygon_index", 1, "<i4")
    require(triangles.max() < nv and polygons.max() < npoly, obj.name)
    require(np.array_equal(np.bincount(polygons), np.diff(starts, append=len(loops)) - 2), obj.name)
    start = stream.tell()
    write(stream, world(xyz, mat), triangles, polygons, slots)
    return dict(name=obj.name, layer=layer, vertices=nv, triangles=len(triangles),
                polygons=npoly, materials=materials, offset=start)


def hair_record(stream, name, obj, skin, entry, row):
    hair = obj.data
    count = len(hair.curves)
    size = int(row["points"])
    require(count == int(row["active"]) and len(hair.points) == size * count, name)
    require(len(entry["sha256"]) == 1 + bool(count), name)
    start = stream.tell()
    if count:
        mat = np.array(obj.matrix_world, dtype="<f4")
        require(obj.matrix_world == skin.matrix_world and
                np.allclose(mat[:3, :3].T @ mat[:3, :3], np.eye(3)), name)
        offsets = values(hair.curve_offset_data, "value", 1, "<i4")
        require(np.all(np.diff(offsets) == size), name)
        anchors = np.column_stack([values(hair.attributes[f"Anchor {i}"].data, "value", dtype="<i4")
                                   for i in range(3)])
        weights = values(hair.attributes["Barycentric"].data, "vector", 3)
        xyz = values(hair.points, "position", 3)
        radius = values(hair.points, "radius")
        require(fingerprint(anchors, weights, xyz, radius) == entry["sha256"][-1], name)
        require(anchors.max() < len(skin.data.vertices), name)
        require(np.isfinite(radius).all() and radius.min() >= 0, name)
        write(stream, world(xyz, mat), radius, anchors, weights)
    return dict(name=name, strands=count, points=size, offset=start)


def export(source, mapping):
    pin = json.loads((HERE.parent / "reference/baseline.json").read_bytes())
    data = dict(version=1, source_sha256=digest(source), mapping_sha256=digest(mapping), frame=240)
    require(data["source_sha256"] == pin["inputs"]["Groom.blend"]
            and data["mapping_sha256"] == pin["mapping_sha256"], "Unrecognised sources")
    frozen = json.loads(mapping.read_bytes())
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    print(bl_animation.subdivision_budget(), flush=True)
    scene = bpy.context.scene
    scene.frame_set(data["frame"])
    dg = bpy.context.evaluated_depsgraph_get()
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    require(rig.data.pose_position == pin["pose"] and rig["Body fat percent"] == pin["fat_percent"],
            "Unexpected pose")

    def evaluated(name):
        obj = scene.objects[name]
        require(obj.visible_get() and not obj.hide_render and obj.visible_camera, name)
        return obj.evaluated_get(dg)

    local = ROOT / ".local"
    local.mkdir(exist_ok=True)
    with TemporaryDirectory(dir=local) as directory:
        binary = Path(directory) / "data.bin"
        manifest = Path(directory) / "manifest.json"
        skin = evaluated(SKIN)
        controls = {r["region"]: r for r in read_csv("hair.csv")}
        with binary.open("wb") as stream:
            data["meshes"] = [mesh_record(stream, evaluated(name), entry)
                              for name, entry in frozen["objects"].items()]
            data["hair"] = [hair_record(stream, name, evaluated("Hair | " + name), skin,
                                        entry, controls[name]) for name, entry in frozen["hair"].items()]
        require(sum(m["triangles"] for m in data["meshes"]) == 13_408_377, "Triangle count changed")
        require(digest(source) == data["source_sha256"] and digest(mapping) == data["mapping_sha256"],
                "Changed inputs")
        data["data_sha256"] = digest(binary)
        manifest.write_bytes(json.dumps(data, allow_nan=False, separators=(",", ":")).encode())
        print("data", data["data_sha256"], binary.stat().st_size, "manifest", digest(manifest))
        destination = local / "assembly"
        destination.mkdir(exist_ok=True)
        if all((destination / p.name).is_file() and digest(destination / p.name) == digest(p)
               for p in (binary, manifest)):
            print("Matches existing output byte-for-byte")
            return
        binary.replace(destination / binary.name)
        manifest.replace(destination / manifest.name)


if __name__ == "__main__":
    export(*(Path(arg).resolve() for arg in sys.argv[1:]))
