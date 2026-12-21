"""Check each evaluated skin, lining and fat surface before sampling normals."""
import json
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

import bl_animation
import bpy
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from extract_normals import EDITABLE, MANIFEST, digest, normals, require, transform, values, world

ROOT = HERE.parents[1]
LOCAL = ROOT / ".local"


def sample(scene, rig, base, original, percent, stream):
    rig["Body fat percent"] = float(percent)
    rig.update_tag()
    bpy.context.view_layer.update()
    dg = bpy.context.evaluated_depsgraph_get()
    state = (LOCAL / f"fat/{percent}.bin").read_bytes() if percent > 12 else None
    offset = 0
    for i in EDITABLE:
        entry = base["meshes"][i]
        obj = scene.objects[entry["name"]].evaluated_get(dg)
        mesh = obj.data
        matrix = np.asarray(obj.matrix_world, dtype="<f4")
        xyz = world(values(mesh.vertices, "co", 3), matrix)
        original.seek(entry["offset"])
        source = original.read(xyz.nbytes)
        if state is not None:
            source = state[offset:offset + xyz.nbytes]
            xyz = np.ascontiguousarray(
                xyz[:, [0, 2, 1]].astype(np.float64) / [1000, 1000, -1000], dtype="<f4")
        offset += xyz.nbytes
        require(len(xyz) == entry["vertices"] and xyz.tobytes() == source, f"Position mismatch {i}")
        mesh.calc_loop_triangles()
        for field in [values(mesh.loop_triangles, "vertices", 3, "<i4"),
                      values(mesh.loop_triangles, "polygon_index", 1, "<i4"),
                      values(mesh.polygons, "material_index", 1, "<i4")]:
            require(original.read(field.nbytes) == field.tobytes(), f"Topology mismatch {i}")
        require(not np.any(values(mesh.edges, "use_edge_sharp", 1, bool)), f"Unexpected sharp edge {i}")
        # Two meshes also contain flat fitting boxes. These vertices are
        # discarded in the shader. Check smooth corners on all other faces.
        if mesh.normals_domain == "CORNER":
            smooth = values(mesh.polygons, "use_smooth", 1, bool).ravel()
            require(not mesh.has_custom_normals, f"Unexpected custom normals {i}")
            require(int((~smooth).sum()) == {57: 12, 1652: 6}[i], f"Unexpected flat faces {i}")
            slots = values(mesh.loops, "vertex_index", 1, "<i4").ravel()
            corners = values(mesh.corner_normals, "vector", 3)
            starts = values(mesh.polygons, "loop_start", 1, "<i4").ravel()
            keep = np.repeat(smooth, np.diff(starts, append=len(slots)))
            box = np.r_[0:8, 133099:133107] if i == 57 else np.arange(8)
            require(np.array_equal(np.unique(slots[~keep]), box), f"Flat faces moved on {i}")
            require(not np.isin(slots[keep], box).any(), f"Fitting box shares a corner on {i}")
            # Blender's fan calculation can differ at rounding boundaries
            # from vertex_normals. Use actual smooth loop values and reject
            # split fans rather than averaging across them.
            points = values(mesh.vertex_normals, "vector", 3)
            points[slots[keep]] = corners[keep]
            require(np.array_equal(corners[keep], points[slots[keep]]), f"Split normals {i}")
            vectors, _, _ = transform(points, matrix[:3, :3])
        else:
            require(mesh.normals_domain == "POINT", f"Unexpected normals domain on {i}")
            vectors, _, _ = normals(mesh, matrix[:3, :3])
        stream.write(np.ascontiguousarray(vectors))
    print(f"Matched {percent}% ({offset // 12:,} points)", flush=True)


def main(source, dest):
    manifest = LOCAL / "assembly/manifest.json"
    data = LOCAL / "assembly/data.bin"
    require(digest(manifest) == MANIFEST, "Unexpected manifest")
    base = json.loads(manifest.read_bytes())
    require(digest(data) == base["data_sha256"], "Unexpected assembly")
    require(digest(source) == base["source_sha256"], "Unexpected scene")
    require(dest.suffix == ".bin" and not dest.exists(), "Use a fresh .bin destination")
    pin = json.loads((HERE.parent / "reference/baseline.json").read_bytes())
    require(bpy.app.version_string == pin["blender"], "Unexpected Blender build")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    print(bl_animation.subdivision_budget(), flush=True)
    scene = bpy.context.scene
    scene.frame_set(base["frame"])
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    require(rig.data.pose_position == "REST" and rig["Body fat percent"] == 12, "Wrong rest state")
    dest.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=dest.parent) as work:
        path = Path(work) / "dynamic.bin"
        with data.open("rb") as original, path.open("xb") as output:
            for percent in range(12, 33):
                sample(scene, rig, base, original, percent, output)
        require(digest(source) == base["source_sha256"], "Source file changed")
        require(path.stat().st_size == 407459 * 12 * 21, "Truncated normals")
        sha = digest(path)
        require(sha == "964b37932517276ed2eefb30154f5da036d8981d51ee742d120e0dd54a7acb6d",
                "Different editable normals")
        print(path.stat().st_size, sha, flush=True)
        path.rename(dest)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
