"""Private M0 depth replay. Requires the exact Blender source and verified mapping."""
import ctypes as ct
import json
import sys
from pathlib import Path

import bl_animation
import bpy
import numpy as np

REF = Path(__file__).resolve().parents[1] / "reference"
sys.path.insert(0, str(REF))
from freeze import digest, fingerprint, values

WIDTH, HEIGHT, TOP = 1024, 1920, 1820
VIEWS = ("front", "side")
COVER = slice(TOP - 1250, TOP - 400)
BLUE = [0, 90, 255]


def project(xyz, view):
    x, y, z = xyz.T
    u, depth = (x, y) if view == "front" else (y, -x)
    p = np.column_stack((u + WIDTH / 2, TOP - z, depth))
    if (not np.isfinite(p).all() or (p[:, :2] < 0).any()
            or (p[:, :2] >= [WIDTH, HEIGHT]).any()):
        raise ValueError("Invalid or cropped projection")
    return np.ascontiguousarray(p, dtype=np.float64)


def buffers():
    return {v: np.full((HEIGHT, WIDTH), np.inf, np.float32) for v in VIEWS}


def load_kernel(path):
    draw = ct.CDLL(str(path.resolve())).draw
    draw.restype = ct.c_bool
    n = ct.c_size_t
    array = np.ctypeslib.ndpointer
    draw.argtypes = [array(np.float32, 2, (HEIGHT, WIDTH), "C_CONTIGUOUS,ALIGNED,WRITEABLE"),
                     n, n, array(np.float64, 2, flags="C_CONTIGUOUS,ALIGNED"), n,
                     array(np.uint32, 2, flags="C_CONTIGUOUS,ALIGNED"), n]
    return draw


def plot(path, depth):
    # No unmasked colour buffer or depth file is written, even for individual layers.
    valid = np.isfinite(depth)
    valid[COVER] = False
    rgb = np.zeros((*depth.shape, 3), np.uint8)
    intensity = np.clip(140 - depth[valid] * 0.25, 1, 255).astype(np.uint8)
    rgb[valid] = intensity[:, None]
    rgb[COVER] = BLUE
    header = f"P6\n{WIDTH} {HEIGHT}\n255\n".encode()
    path.write_bytes(header + rgb.tobytes())
    written = np.frombuffer(path.read_bytes(), np.uint8, offset=len(header)).reshape(rgb.shape)
    if not np.all(written[COVER] == BLUE):
        raise RuntimeError("Invalid coverage")
    return digest(path)


def report(out, key, layers, combined, inventory):
    result = {"inventory": inventory}
    for view, z in layers.items():
        visible = np.isfinite(z)
        samples = z[visible]
        if not samples.size:
            raise ValueError(f"No depth samples for {key} {view}")
        minimum, median, maximum = np.percentile(samples, [0, 50, 100])
        result[view] = {
            "occupied_px": len(samples),
            "covered_occupied_px": int(visible[COVER].sum()),
            "depth_mm": [float(minimum), float(median), float(maximum)],
            "masked_ppm_sha256": plot(out / f"{key}-{view}.ppm", z),
        }
        np.minimum(combined[view], z, out=combined[view])
    return result


def raster_layer(draw, dg, scene, records, layers):
    n = 0
    for name, entry in records:
        obj = scene.objects[name]
        ev = obj.evaluated_get(dg)
        mesh = ev.data
        xyz = values(mesh.vertices, "co", 3)
        mat = np.array(ev.matrix_world, dtype="<f4")
        actual = fingerprint(xyz, mat, values(mesh.loops, "vertex_index", dtype="<i4"),
                             values(mesh.polygons, "loop_start", dtype="<i4"),
                             values(mesh.polygons, "material_index", dtype="<i4"))
        if (entry["geometry_sha256"] != actual or not obj.visible_get()
                or obj.hide_render or not obj.visible_camera):
            raise ValueError(f"Geometry/visibility mismatch: {name}")
        world = xyz @ mat[:3, :3].T + mat[:3, 3]
        mesh.calc_loop_triangles()
        tris = values(mesh.loop_triangles, "vertices", 3, "<i4").view(np.uint32)
        if not len(tris):
            raise ValueError(f"No triangles: {name}")
        n += len(tris)
        for view, depth in layers.items():
            p = project(world, view)
            if not draw(depth, WIDTH, HEIGHT, p, len(p), tris, len(tris)):
                raise ValueError(f"Invalid triangle indices: {name}")
    return {"meshes": len(records), "triangles": n}


def groom(dg, scene, regions, layers):
    count = points = 0
    for name, entry in regions.items():
        obj = scene.objects["Hair | " + name]
        ev = obj.evaluated_get(dg)
        h = ev.data
        if not obj.visible_get() or obj.hide_render or not obj.visible_camera:
            raise ValueError(f"Missing groom: {name}")
        if not len(h.curves):
            if len(entry["sha256"]) != 1:
                raise ValueError(f"Unexpected empty region: {name}")
            continue
        ix = np.column_stack([values(h.attributes[f"Anchor {i}"].data, "value", dtype="<i4")
                              for i in range(3)])
        weights = values(h.attributes["Barycentric"].data, "vector", 3)
        xyz = values(h.points, "position", 3)
        if fingerprint(ix, weights, xyz, values(h.points, "radius")) != entry["sha256"][-1]:
            raise ValueError(f"Changed groom: {name}")
        mat = np.array(ev.matrix_world, dtype="<f4")
        world = xyz @ mat[:3, :3].T + mat[:3, 3]
        for view, depth in layers.items():
            x, y, z = project(world, view).T
            np.minimum.at(depth, (y.astype(int), x.astype(int)), z.astype(np.float32))
        count += len(h.curves)
        points += len(xyz)
    return {"regions": len(regions), "active": count, "points": points}


def main(source, mapping, library, out):
    pin = json.loads((REF / "baseline.json").read_bytes())
    if digest(source) != pin["inputs"]["Groom.blend"] or digest(mapping) != pin["mapping_sha256"]:
        raise ValueError("Use the pinned source and verified freeze mapping")
    frozen = json.loads(mapping.read_bytes())
    draw = load_kernel(library)
    out.mkdir(parents=True, exist_ok=False)
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    print(bl_animation.subdivision_budget(), flush=True)
    scene = bpy.context.scene
    scene.frame_set(240)
    dg = bpy.context.evaluated_depsgraph_get()
    grouped = {}
    for name, entry in frozen["objects"].items():
        grouped.setdefault(entry["layer_id"], []).append((name, entry))
    if len(grouped) != pin["layers"]:
        raise ValueError("Missing layers")
    combined, results = buffers(), {}
    for key, records in sorted(grouped.items()):
        layers = buffers()
        inventory = raster_layer(draw, dg, scene, records, layers)
        results[key] = report(out, key, layers, combined, inventory)
    triangles = sum(r["inventory"]["triangles"] for r in results.values())
    layers = buffers()
    hair = groom(dg, scene, frozen["hair"], layers)
    if any(hair[k] != pin["inventory"][k] for k in ("active", "points")):
        raise ValueError("Changed active groom")
    results["groom"] = report(out, "groom", layers, combined, hair)
    results["combined"] = report(out, "combined", combined, combined, {"triangles": triangles})
    if digest(source) != pin["inputs"]["Groom.blend"]:
        raise ValueError("Source changed")
    data = {"frame": 240, "mapping_sha256": digest(mapping), "layers": results}
    (out / "depth.json").write_text(json.dumps(data, sort_keys=True, indent=2) + "\n",
                                    encoding="utf8", newline="\n")
    print(results["combined"], flush=True)


if __name__ == "__main__":
    main(*(Path(a).resolve() for a in sys.argv[1:]))
