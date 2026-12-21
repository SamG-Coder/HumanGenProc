"""Extract the pinned frame's smooth vertex normals with BlenderCLI.

    blender.exe tools/assembly/extract_normals.py Groom.blend .local/fields-audit/normals.bin

Headerless, little-endian f32 triples in renderer axes (X, Z, -Y), following
the base manifest's mesh and vertex order. Omit only the four editable meshes.
Always include the 457 base meshes that can be replaced at render resolution.
Keep this private field out of the browser and the public repository.
"""
import json
import sys
from collections import Counter
from pathlib import Path
from tempfile import TemporaryDirectory

import bl_animation
import bpy
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from export import digest, require, values, world, write

ROOT = HERE.parents[1]
MANIFEST = "2dd71cced6cf3a290a1811c14e5ecb59987b24a6699c2244ec39f8f57289c573"
EDITABLE = (57, 1000, 1001, 1652)


def check_geometry(stream, mesh, matrix, row):
    """Match the actual per-vertex order, topology and slot arrays before use."""
    name = row["name"]
    require(stream.tell() == row["offset"], f"Unexpected mesh offset for {name}")
    require([m.name if m else None for m in mesh.materials] == row["materials"], name)
    mesh.calc_loop_triangles()
    require((len(mesh.vertices), len(mesh.loop_triangles), len(mesh.polygons)) ==
            (row["vertices"], row["triangles"], row["polygons"]), name)
    for key, array in (
        ("positions", world(values(mesh.vertices, "co", 3), matrix)),
        ("indices", values(mesh.loop_triangles, "vertices", 3, "<i4")),
        ("faces", values(mesh.loop_triangles, "polygon_index", dtype="<i4")),
        ("slots", values(mesh.polygons, "material_index", dtype="<i4")),
    ):
        require(stream.read(array.nbytes) == array.tobytes(), f"Changed {key} for {name}")


def edge_exceptions(mesh):
    """Count polygon edge incidences, ignoring internal triangulation edges."""
    edges = values(mesh.edges, "vertices", 2, "<i4")
    ids = values(mesh.loops, "edge_index", dtype="<i4")
    starts = values(mesh.loops, "vertex_index", dtype="<i4")
    uses = np.bincount(ids, minlength=len(edges))
    forward = np.bincount(ids[edges[ids, 0] == starts], minlength=len(edges))
    return dict(loose=int((uses == 0).sum()), boundary=int((uses == 1).sum()),
                multiple=int((uses > 2).sum()), winding=int(((uses == 2) & (forward != 1)).sum()))


def normals(mesh, linear):
    vectors = values(mesh.vertex_normals, "vector", 3)
    require(len(vectors) == len(mesh.vertices), f"Missing point normals on {mesh.name}")
    return transform(vectors, linear)


def transform(points, linear):
    # Normal covectors use inverse transpose, expressed here as row vectors.
    # Preserve world-space triangle orientation under a reflection. The
    # renderer basis itself is a proper rotation, not a reflection.
    det = np.linalg.det(linear)
    require(np.isfinite(det) and det != 0, "Singular normal transform")
    vectors = points @ np.linalg.inv(linear)
    if det < 0:
        vectors *= -1
    lengths = np.linalg.norm(vectors, axis=1)
    require(np.isfinite(lengths).all(), "Nonfinite normal")
    vectors /= np.where(lengths == 0, 1, lengths)[:, None]
    canonical = vectors[:, [0, 2, 1]]
    canonical[:, 2] *= -1
    return canonical, int((lengths == 0).sum()), bool(det < 0)


def extract(scene, rows, original, output):
    graph = bpy.context.evaluated_depsgraph_get()
    counts = Counter()
    exceptions = {}
    for index, row in enumerate(rows):
        obj = scene.collection.children[row["layer"]].all_objects[row["name"]]
        require(obj.visible_get() and not obj.hide_render and obj.visible_camera, obj.name)
        evaluated = obj.evaluated_get(graph)
        mesh = evaluated.data
        matrix = np.array(evaluated.matrix_world, dtype="<f4")
        check_geometry(original, mesh, matrix, row)
        counts[mesh.normals_domain] += 1
        details = edge_exceptions(mesh)
        if mesh.normals_domain != "POINT":
            details["domain"] = mesh.normals_domain
        if index in EDITABLE:
            counts["editable"] += 1
        else:
            require(mesh.normals_domain == "POINT",
                    f"Cannot store {mesh.normals_domain} normals for {index}: {obj.name}")
            vectors, zero, mirrored = normals(mesh, matrix[:3, :3])
            details.update(zero_normals=zero, mirrored=mirrored)
            write(output, vectors)
            counts.update(meshes=1, vertices=len(vectors))
        if any(details.values()):
            exceptions[index] = {key: value for key, value in details.items() if value}
    require(counts["meshes"] == 2160 and counts["vertices"] == 6_323_331, "Unexpected mesh inventory")
    return dict(counts=counts, exceptions=exceptions)


def main(source, destination):
    folder = ROOT / ".local/assembly"
    manifest = folder / "manifest.json"
    payload = folder / "data.bin"
    require(destination.suffix == ".bin" and destination not in (source, payload),
            "Provide a separate private output .bin file")
    require(digest(manifest) == MANIFEST, "Expected the pinned assembly manifest")
    base = json.loads(manifest.read_bytes())
    require(digest(payload) == base["data_sha256"], "Changed assembly payload")
    require(digest(source) == base["source_sha256"], "Unexpected Blender source")
    pin = json.loads((HERE.parent / "reference/baseline.json").read_bytes())
    require(bpy.app.version_string == pin["blender"], "Unexpected Blender build")
    rows = base["meshes"]
    editable = tuple(i for i, row in enumerate(rows) if row["layer"][:3] in ("T02", "T09", "T11"))
    require(editable == EDITABLE, "Editable mesh order changed")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    print(bl_animation.subdivision_budget(), flush=True)
    scene = bpy.context.scene
    scene.frame_set(base["frame"])
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    require(rig.data.pose_position == pin["pose"] and rig["Body fat percent"] == pin["fat_percent"],
            "Unexpected reference pose")
    destination.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=destination.parent) as temp:
        binary = Path(temp) / "normals.bin"
        with payload.open("rb") as original, binary.open("wb") as output:
            report = extract(scene, rows, original, output)
        require(digest(source) == base["source_sha256"] and digest(manifest) == MANIFEST
                and digest(payload) == base["data_sha256"], "Inputs changed during extraction")
        report.update(bytes=binary.stat().st_size, sha256=digest(binary))
        require(report["bytes"] == report["counts"]["vertices"] * 12, "Incomplete normal field")
        require(report["sha256"] == "ecb90d9fe70fa7815a0d6f3df3845380e12f1a92a7667554360d732f7b789575",
                "Different fixed normals")
        if destination.exists():
            require(digest(destination) == report["sha256"], "Destination already contains different data")
        else:
            binary.rename(destination)
        print(json.dumps(report))


if __name__ == "__main__":
    args = sys.argv[1:]
    if args[:1] == ["--"]:
        args = args[1:]
    require(len(args) == 2, "Usage: extract_normals.py Groom.blend output.bin")
    main(*(Path(arg).resolve() for arg in args))
