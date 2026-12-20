"""Audit a private frame-240 Blender snapshot. Run with BlenderCLI, not CPython."""
import csv
import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

import bl_animation
import bpy
import numpy as np

RESEARCH = Path(__file__).resolve().parents[2] / "research"
SKIN = "Skin   |   Outer surface"


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def values(data, key, width=1, dtype="<f4"):
    buffer = np.empty(len(data) * width, dtype=dtype)
    data.foreach_get(key, buffer)
    return buffer.reshape(-1, width) if width > 1 else buffer


def fingerprint(*arrays):
    h = hashlib.sha256()
    for a in arrays:
        h.update(str((a.dtype.str, a.shape)).encode("ascii"))
        h.update(np.ascontiguousarray(a))
    return h.hexdigest()


def read_csv(name):
    with (RESEARCH / name).open(encoding="utf8", newline="") as f:
        return list(csv.DictReader(f))


class HeadDepth:
    """Nearest vertex samples, one mm bins. Restrict output to the head."""
    def __init__(self):
        self.maps = {}

    def sample(self, layer, world):
        head = world[world[:, 2] >= 1450]
        for side in (False, True):
            horizontal, depth = (head[:, 1], -head[:, 0]) if side else (head[:, 0], head[:, 1])
            x = np.floor(horizontal + 160).astype(int)
            y = np.floor(1770 - head[:, 2]).astype(int)
            use = (x >= 0) & (x < 320) & (y >= 0) & (y < 320)
            key = (layer, "side" if side else "front")
            if key not in self.maps:
                self.maps[key] = np.full((320, 320), np.inf, np.float32)
            np.minimum.at(self.maps[key], (y[use], x[use]), depth[use])

    def save(self, out):
        for view in ("front", "side"):
            buffers = [a for (_, name), a in self.maps.items() if name == view]
            self.maps["combined", view] = np.minimum.reduce(buffers)
        occupancy = {}
        for (layer, view), a in self.maps.items():
            key = f"{layer}-{view}"
            valid = np.isfinite(a)
            occupancy[key] = int(valid.sum())
            if valid.any():
                # Zero is background. Higher intensities represent closer vertices.
                image = np.zeros_like(a, dtype=np.uint8)
                image[valid] = np.clip(128 - a[valid] * 0.75, 1, 255)
                (out / (key + ".pgm")).write_bytes(b"P5\n320 320\n255\n" + image.tobytes())
        return occupancy


def check(scene, expected, regions, out):
    errors, mapping, hair = [], {}, {}
    scene.frame_set(240)
    dg = bpy.context.evaluated_depsgraph_get()
    layers = json.loads(scene["counts"])
    depth = HeadDepth()
    counts = Counter()
    public = {r["metric"]: int(r["value"]) for r in read_csv("anatomy.csv")
              if r["scope"] == "mesh_inventory"}
    if {" ".join(k.split()): n for k, n in layers.items()} != public:
        errors.append("Public layer counts differ")
    if expected["issues"]:
        errors.append("Input audit flags")
    for layer, size in sorted(layers.items()):
        collection = scene.collection.children[layer]
        if collection.hide_render or len(collection.all_objects) != size:
            errors.append(f"Layer unavailable or count changed: {layer}")
        for obj in collection.all_objects:
            if obj.type != "MESH":
                errors.append(f"Unexpected type: {obj.name}")
                continue
            ev = obj.evaluated_get(dg)
            mesh = ev.data
            materials = [m.name if m else None for m in mesh.materials]
            indices = values(mesh.polygons, "material_index", dtype="<i4")
            row = [layer, len(mesh.vertices), len(mesh.polygons), materials]
            if (obj.name in mapping or expected["rows"].get(obj.name) != row
                    or not obj.visible_get() or obj.hide_render or not obj.visible_camera
                    or not len(indices) or any(i < 0 or i >= len(materials) or not materials[i]
                                               for i in np.unique(indices))):
                errors.append(f"Object audit failed: {obj.name}")
            xyz = values(mesh.vertices, "co", 3)
            mat = np.array(ev.matrix_world, dtype="<f4")
            world = xyz @ mat[:3, :3].T + mat[:3, 3]
            if not np.isfinite(world).all():
                errors.append(f"Invalid coordinates: {obj.name}")
                continue
            depth.sample(hashlib.sha256(layer.encode()).hexdigest()[:16], world)
            loops = values(mesh.loops, "vertex_index", dtype="<i4")
            starts = values(mesh.polygons, "loop_start", dtype="<i4")
            mapping[obj.name] = {
                "id": "mesh:" + obj.name, "inventory": row,
                "layer_id": hashlib.sha256(layer.encode()).hexdigest()[:16],
                "geometry_sha256": fingerprint(xyz, mat, loops, starts, indices),
                "modifiers": [(m.type, m.name, m.show_viewport, m.show_render) for m in obj.modifiers],
            }
            counts.update(meshes=1, vertices=len(xyz), polygons=len(indices))
    if mapping.keys() != expected["rows"].keys():
        errors.append("Missing or additional mesh names")
    settings = json.loads(scene["Groom inputs"])
    skin = scene.objects[SKIN].evaluated_get(dg)
    vertices = values(skin.data.vertices, "co", 3)
    table = read_csv("hair.csv")
    if len(table) != len(regions) or {r["region"] for r in table} != set(regions):
        errors.append("Region inventory changed")
    for row in table:
        name = row["region"]
        obj = scene.objects["Hair | " + name]
        ev = obj.evaluated_get(dg)
        source, curves = obj.data, ev.data
        cfg = regions[name]
        inputs = obj.modifiers[0].properties.inputs
        melanin = next(n for n in source.materials[0].node_tree.nodes
                       if n.type == "BSDF_HAIR_PRINCIPLED").inputs["Melanin"].default_value
        for column, field, actual in (
            ("pool", "count", len(source.curves)), ("active", "active", len(curves.curves)),
            ("points", "points", len(source.points) / len(source.curves)),
            ("amount_pct", "default", inputs[settings["Amount %"]]["value"]),
            ("coarse_pct", "terminal", inputs[settings["Coarse hairs %"]]["value"]),
            ("melanin", "shade", melanin),
        ):
            if not all(abs(actual - v) < 1e-5 for v in (cfg[field], float(row[column]))):
                errors.append(f"{name}: {column} mismatch ({actual})")
        if (not obj.visible_get() or obj.hide_render or not obj.visible_camera
                or obj["Source surface"] != SKIN or ev.matrix_world != skin.matrix_world
                or len(curves.points) != len(curves.curves) * cfg["points"]
                or (len(curves.curves) and len(curves.materials) != 1)):
            errors.append(f"Attachment or visibility failed: {name}")
        bindings = []
        for h in (source, curves):
            if not len(h.curves):
                continue
            ix = np.column_stack([values(h.attributes[f"Anchor {i}"].data, "value", dtype="<i4")
                                  for i in range(3)])
            weights = values(h.attributes["Barycentric"].data, "vector", 3)
            if (ix.min() < 0 or ix.max() >= len(vertices) or not np.isfinite(weights).all()
                    or np.max(abs(weights.sum(axis=1) - 1)) > 1e-5):
                raise ValueError(f"Invalid anchor: {name}")
            coords = values(h.points, "position", 3)
            if not np.isfinite(coords).all():
                raise ValueError(f"Nonfinite curve points: {name}")
            bindings.append(fingerprint(ix, weights, coords, values(h.points, "radius")))
        error = 0.0
        if len(curves.curves):
            roots = coords[::cfg["points"]]
            error = float(np.linalg.norm(roots - np.einsum("ij,ijk->ik", weights, vertices[ix]),
                                         axis=1).max())
            if error > 0.05:
                errors.append(f"Root drift: {name}")
            depth.sample("groom", coords)
        hair[name] = {"id": "hair:" + name, "sha256": bindings, "max_root_mm": error}
        counts.update(candidates=len(source.curves), active=len(curves.curves),
                      points=len(curves.points), candidate_points=len(source.points))
    # The original scene has two non-anatomical planes outside the anatomy collections.
    helpers = {}
    covered = mapping.keys() | {"Hair | " + k for k in hair}
    for obj in scene.objects:
        if obj.name in covered:
            continue
        helpers[obj.name] = obj.type
        if obj.type in {"LIGHT", "CAMERA", "ARMATURE", "EMPTY"}:
            continue
        material = {"Earth": "Damp earth", "Haze": "Distant haze"}.get(obj.name)
        if (not material or obj.type != "MESH" or len(obj.data.vertices) != 4
                or len(obj.data.polygons) != 1 or not obj.active_material
                or obj.active_material.name != material):
            errors.append(f"Unmapped object: {obj.name}")
    if not {"Earth", "Haze"} <= helpers.keys():
        errors.append("Missing scene planes")
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    details = {"helpers": helpers, "objects": mapping, "hair": hair, "issues": errors,
               "head_depth_pixels": depth.save(out)}
    (out / "mapping.json").write_text(json.dumps(details, sort_keys=True, indent=2), encoding="utf8", newline="\n")
    return {"helper_types": dict(Counter(helpers.values())), "frame": scene.frame_current, "pose": rig.data.pose_position,
            "fat_percent": rig["Body fat percent"], "layers": len(layers), "regions": len(hair),
            "inventory": dict(counts), "issue_count": len(errors),
            "max_root_error_mm": max(r["max_root_mm"] for r in hair.values()),
            "mapping_sha256": digest(out / "mapping.json")}


def main(source, out):
    paths = [source / "Groom.blend", source / "hair-eyes.json", source / "strand-data/regions.json"]
    hashes = {p.name: digest(p) for p in paths}
    baseline = json.loads(Path(__file__).with_name("baseline.json").read_bytes())
    if hashes != baseline["inputs"]:
        raise ValueError("Unexpected study inputs. Stop before opening Blender data.")
    out.mkdir(parents=True, exist_ok=False)
    bpy.ops.wm.open_mainfile(filepath=str(paths[0]), use_scripts=False)
    print(bl_animation.subdivision_budget(), flush=True)
    result = check(bpy.context.scene, json.loads(paths[1].read_bytes()),
                   json.loads(paths[2].read_bytes()), out)
    result.update(inputs=hashes, blender=bpy.app.version_string)
    if hashes != {p.name: digest(p) for p in paths}:
        raise RuntimeError("Inputs changed during audit")
    (out / "summary.json").write_text(json.dumps(result, indent=2, sort_keys=True) + "\n",
                                       encoding="utf8", newline="\n")
    print(result, flush=True)
    if result["issue_count"]:
        raise RuntimeError("Audit failed. Inspect local mapping.json")


if __name__ == "__main__":
    main(*(Path(a).resolve() for a in sys.argv[1:]))
