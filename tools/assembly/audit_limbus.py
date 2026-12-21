"""Recompute the pre-fit T12 fade from the native sclera with BlenderCLI.

    & $env:BLENDERCLI_EXE tools/assembly/audit_limbus.py "$env:STUDY_DIR/Groom.blend"

Reports the frame-240 local calibration used by Rust. Reads the original
meshes and compares the unquantised Float attributes before checking UNORM8.
"""

import json
from pathlib import Path
import sys

import bpy
import numpy as np
from mathutils.bvhtree import BVHTree

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from export import digest, require, values
from extract_limbus import NAMES, POINTS, RINGS, verify


def fade(mesh):
    """Cast along local meridians before fitting the bulbar shell."""
    xyz = values(mesh.vertices, "co", 3).astype(np.float64)
    faces = [face.vertices[:] for face in mesh.polygons]
    surface = BVHTree.FromPolygons(xyz.tolist(), faces)
    edges = values(mesh.edges, "vertices", 2, "<i4")
    lengths = np.linalg.norm(xyz[edges[:, 0]] - xyz[edges[:, 1]], axis=1)
    step = np.median(lengths)
    counts = np.bincount(values(mesh.loops, "edge_index", dtype="<i4"), minlength=len(edges))
    rim = xyz[np.unique(edges[counts == 1])]
    require(len(rim) == 32 and np.all((counts == 1) | (counts == 2)), "Invalid scleral edges")
    rim = rim[np.argsort(np.arctan2(rim[:, 2], rim[:, 0]))]
    spans = np.roll(rim, -1, axis=0) - rim
    width = POINTS // len(rim)
    points = np.empty((RINGS, POINTS, 3))
    for column in range(POINTS):
        edge, offset = divmod(column, width)
        start = rim[edge] + spans[edge] * offset / width
        points[0, column] = start
        polar = np.arccos(-start[1] / np.linalg.norm(start))
        x, z = start[[0, 2]] / np.linalg.norm(start[[0, 2]])
        for ring in range(1, RINGS):
            theta = polar + (np.pi / 2 - polar) * ring / (RINGS - 1)
            ray = np.array([x * np.sin(theta), -np.cos(theta), z * np.sin(theta)])
            point = surface.ray_cast(ray * 25, -ray, 24)[0]
            require(point is not None, f"Missing surface at {column}, ring {ring}")
            points[ring, column] = point[:]
    lengths = np.linalg.norm(np.diff(points, axis=0), axis=2)
    depth = np.vstack([np.zeros(POINTS), lengths.cumsum(axis=0)])
    t = np.clip(depth / step, 0, 1)
    return float(step), (1 - 0.55 * t * t * (3 - 2 * t)).astype("<f4").ravel()


def audit(source):
    pin = json.loads((HERE.parent / "reference/baseline.json").read_bytes())
    expected = pin["inputs"]["Groom.blend"]
    require(digest(source) == expected, "Unrecognised source")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    scene = bpy.context.scene
    scene.frame_set(pin["frame"])
    graph = bpy.context.evaluated_depsgraph_get()
    payload = bytearray()
    for name in NAMES:
        globe = scene.objects["Sclera." + name[-1]]
        matrix = np.array(globe.matrix_world)
        require(np.max(abs(matrix[:3, :3] - np.eye(3))) < 5e-12, "Eye axes changed")
        step, predicted = fade(globe.data)
        mesh = scene.objects[name].evaluated_get(graph).data
        saved = values(mesh.attributes["Limbal transition"].data, "value")
        require(np.array_equal(saved, predicted), f"Float transition mismatch on {name}")
        opacity = 1.0 - predicted.astype(np.float64)
        payload.extend(np.floor(opacity * 255 + 0.5).astype("u1").tobytes())
        from export import world
        xyz = world(values(globe.data.vertices, "co", 3), matrix.astype("<f4"))
        points = ((xyz.astype(float) / 1000).astype("<f4") * 1000).astype(float)
        centre = (points.min(axis=0) + points.max(axis=0)) / 2
        print(globe.name, "offset_mm", (matrix[:3, 3] - centre).tolist(), "step_mm", step)
    verify(payload)
    require(digest(source) == expected, "Source changed during audit")
    print("Verified Float and UNORM8 transition samples", len(payload))


if __name__ == "__main__":
    audit(Path(sys.argv[1]).resolve())
