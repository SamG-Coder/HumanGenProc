"""Compare protected Blender snapshots on the same stride and audit bone ranges.

Run with system Python after packaging the private split studio. No renders,
vertex data or identifiers from the subject are written to the public tree.
"""
import json
from pathlib import Path
import sys

import numpy as np
from scipy.spatial.transform import Rotation

from pack_walk import LOCAL, require, rigid_segments


def audit_rigid(package, rows, names):
    segments = rigid_segments(names)
    index = {m["name"]: m for m in rows}
    for lod in ("full", "viewport"):
        doc = json.loads((package / "bake" / (lod + ".json")).read_bytes())
        maximum = pages = 0
        with (LOCAL / "assembly/data.bin").open("rb") as stream:
            for layer in np.unique(segments[:, 0]):
                corners = []
                for _, bone, limit in segments[segments[:, 0] == layer]:
                    mesh = index[names[bone]]
                    stream.seek(mesh["offset"])
                    xyz = np.fromfile(stream, "<f4", count=mesh["vertices"] * 3).reshape(-1, 3)
                    triangles = np.fromfile(stream, "<u4", count=mesh["triangles"] * 3)
                    corners.append(xyz[triangles])
                    require(sum(map(len, corners)) == limit, "Changed triangle boundary")
                points = np.vstack(corners)[:, [0, 2, 1]] * [.001, .001, -.001]
                start = 0
                for chunk in reversed(doc["chunks"]):
                    for page in reversed(chunk["pages"]):
                        if page["layer"] != layer:
                            continue
                        end = start + 3 * page["triangles"]
                        mesh = points[start:end]
                        bounds = np.array([mesh.min(0), mesh.max(0)])
                        maximum = max(maximum, np.max(np.abs(bounds - page["bounds"])) * 1000)
                        pages += 1
                        start = end
                require(start == len(points), "Missing skeletal indices")
        print(lod, pages, "bone pages, maximum bounds difference mm", maximum)
        require(maximum < .001, "Bone order changed")


def audit_surface(work, rows):
    # The comparison uses exactly the exposed upper-thigh bands in the GPU
    # readback test. Fit neither the pose nor the skin to these samples.
    count = rows[1652]["vertices"]
    offset = 12 * sum(rows[i]["vertices"] for i in (57, 1000, 1001))
    rest = np.fromfile(LOCAL / "fat/14.bin", "<f4", offset=offset, count=3 * count).reshape(-1, 3)
    poses = np.load(work / "walk.npy")[:-1].astype(float)
    original = np.load(work / "skin.npz")
    after = np.load(work / "bound.npy")
    print("Reweighted T09 rows", np.any(after != original["weights"], axis=1).sum())
    for label, sign, expected in (("right", -1, 671), ("left", 1, 685)):
        selected = (rest[:, 0] * sign > 0) & (rest[:, 1] >= .575) & (rest[:, 1] < .625)
        selected[:8] = False  # non-anatomical fitting landmarks
        require(selected.sum() == expected, "Unexpected thigh sample")
        femur = original["names"].tolist().index("Femur - " + label)
        reference = []
        for q, d in poses[:, femur]:
            # Rotation and translation of this one bone, measured independently
            # of the multi-bone skinning implementation.
            translation = 2 * (q[3] * d[:3] - d[3] * q[:3] + np.cross(q[:3], d[:3])) / (q @ q)
            reference.append(Rotation.from_quat(q).apply(rest[selected]) + translation)
        drift = []
        for stage in ("audit", "corrected"):
            skin = np.stack([np.fromfile(work / stage / f"{i:03d}.bin", "<f4").reshape(-1, 3)[selected]
                             for i in range(len(poses))])
            distance = 1000 * np.linalg.norm(skin - reference, axis=-1)
            drift.append(np.percentile(distance, 95))
            print(label, stage, "offset from rigid femur mm p50, p95, peak",
                  np.percentile(distance, [50, 95, 100]).round(4))
        require(drift[1] < drift[0], "No reduction in femoral lag")


if __name__ == "__main__":
    work = Path(sys.argv[1])
    meshes = json.loads((LOCAL / "assembly/manifest.json").read_bytes())["meshes"]
    audit_surface(work, meshes)
    audit_rigid(Path(sys.argv[2]), meshes, np.load(work / "skin.npz")["names"])
