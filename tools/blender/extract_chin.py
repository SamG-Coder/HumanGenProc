"""Extract a local, face-only regression fixture in a fresh background Blender process."""
import hashlib
import json
import sys
from pathlib import Path

import bpy
import numpy as np

SOURCE_SHA256 = "1fb2fa41a069888b3f5f429379d7bd1f6a44af9ea51fe9ce07330ed692ed4730"
OUTPUT = Path(__file__).resolve().parents[2] / ".local"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def fingerprint(path):
    sha = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            sha.update(chunk)
    return sha.hexdigest()


def read(source, field, components=3, dtype=np.float32):
    values = np.empty((len(source), components), dtype=dtype)
    source.foreach_get(field, values.ravel())
    return values


def world_mm(obj, xyz):
    matrix = np.asarray(obj.matrix_world, dtype=np.float64)
    return xyz @ matrix[:3, :3].T + matrix[:3, 3]


def metres(xyz):
    return xyz[..., [0, 2, 1]] * [0.001, 0.001, -0.001]


def sample():
    scene = bpy.context.scene
    scene.frame_set(240)
    chin = scene.objects["Hair | Jaw and chin"]
    skin = scene.objects[chin["Source surface"]]
    modifier = chin.modifiers["Regional hair controls"]
    amount = json.loads(scene["Groom inputs"])["Amount %"]
    ctrl = modifier.properties.inputs[amount]
    require(ctrl["value"] == 0.0, "Unexpected initial expression of the beard")
    require(len(chin.evaluated_get(bpy.context.evaluated_depsgraph_get()).data.curves) == 0,
            "Jaw region was already visible")
    ctrl["value"] = 100.0
    chin.update_tag()
    bpy.context.view_layer.update()
    graph = bpy.context.evaluated_depsgraph_get()
    jaw, face = chin.evaluated_get(graph), skin.evaluated_get(graph)
    hair, mesh = jaw.data, face.data
    require(len(hair.curves) == len(chin.data.curves) == 2636, "Missing strands")
    offsets = read(hair.curve_offset_data, "value", 1, np.int32).ravel()
    require(np.all(np.diff(offsets) == 7), "Unequal curve sizes")
    points = world_mm(jaw, read(hair.points, "position")).reshape(-1, 7, 3)
    anchors = np.column_stack([
        read(hair.attributes[f"Anchor {i}"].data, "value", 1, np.int32)
        for i in range(3)
    ])
    weights = read(hair.attributes["Barycentric"].data, "vector").astype(np.float64)
    vertices = world_mm(face, read(mesh.vertices, "co"))
    mesh.calc_loop_triangles()
    triangles = read(mesh.loop_triangles, "vertices", 3, np.int32)
    return vertices, triangles, anchors, weights, points


def patch(vertices, triangles, anchors, weights, points):
    require(anchors.min() >= 0 and anchors.max() < len(vertices), "Invalid skin anchor")
    require(weights.min() >= 0 and np.abs(weights.sum(axis=1) - 1).max() < 1e-6,
            "Invalid barycentric weights")
    roots = np.einsum("ij,ijk->ik", weights, vertices[anchors])
    errors = np.linalg.norm(points[:, 0] - roots, axis=1)
    print("Root residuals in mm (median, p99, max)", np.percentile(errors, [50, 99, 100]))
    require(errors.max() < 0.001, "Blender root drift exceeds one micron")
    # Expand the actual anchor extent by 10 mm and retain only the connected skin.
    extent = vertices[np.unique(anchors)]
    lo, hi = extent.min(axis=0) - 10, extent.max(axis=0) + 10
    inside = ((vertices >= lo) & (vertices <= hi)).all(axis=1)
    candidates = triangles[inside[triangles].all(axis=1)]
    reached = np.zeros(len(vertices), dtype=bool)
    reached[anchors[0, 0]] = True
    while True:
        selected = candidates[reached[candidates].any(axis=1)]
        if reached[selected].all():
            break
        reached[selected] = True
    used, inverse = np.unique(selected.ravel(), return_inverse=True)
    faces = inverse.reshape(-1, 3)
    require(len(used) > 0 and vertices[used, 2].min() > 1480 and vertices[used, 2].max() < 1560,
            "Unexpected patch location")
    require(np.abs(vertices[used, 0]).max() < 70 and vertices[used, 1].max() < -45,
            "Patch exceeds the jaw crop")
    index = {tuple(t): i for i, t in enumerate(selected)}
    require(len(index) == len(faces), "Duplicate faces")
    require(all(tuple(a) in index for a in anchors), "Missing or reordered Blender anchors")
    print("Patch vertices, faces, strands", len(used), len(faces), len(points))
    return {
        "vertices": metres(vertices[used]).tolist(),
        "triangles": faces.tolist(),
        "strands": [
            {"id": i, "triangle": index[tuple(a)], "weights": w.tolist(), "points": p.tolist()}
            for i, (a, w, p) in enumerate(zip(anchors, weights, metres(points), strict=True))
        ],
    }


def main():
    require(bpy.app.background, "Use a disposable background process")
    source = Path(sys.argv[sys.argv.index("--") + 1]).resolve()
    require(fingerprint(source) == SOURCE_SHA256, "Expected the frozen Groom.blend")
    bpy.ops.wm.open_mainfile(filepath=str(source), load_ui=False, use_scripts=False)
    fixture = patch(*sample())
    require(fingerprint(source) == SOURCE_SHA256, "Source changed during extraction")
    OUTPUT.mkdir(exist_ok=True)
    temp = OUTPUT / "chin.tmp"
    temp.write_text(json.dumps(fixture, allow_nan=False, separators=(",", ":")), encoding="utf-8")
    temp.replace(OUTPUT / "chin.json")


if __name__ == "__main__":
    main()
