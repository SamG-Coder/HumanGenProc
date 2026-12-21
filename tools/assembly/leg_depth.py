"""Measure the lower limbs in the pinned REST study. Run with BlenderCLI.

The resulting intermediate triangle streams are local to the offline baker.
The web package receives only orthographic depth and distance fields.
"""

import json
from pathlib import Path
import struct
import sys

import bl_animation
import bpy
from mathutils.bvhtree import BVHTree
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from extract_normals import MANIFEST, digest, require, values, world

LOCAL = HERE.parents[1] / ".local"
QUALITY = "6d0e0d009800787c6d808f80dd470d1eb17a773ffae17541c8e96198f36e7eb5"
COUNT = 133099
BONES = ("Pelvic girdle", "Thigh knee and leg", "Foot")


def archive(relative, pin):
    base = LOCAL / relative
    path = base.with_suffix(".json")
    require(digest(path) == pin, f"Changed manifest {path.name}")
    data = json.loads(path.read_bytes())
    binary = base.with_suffix(".bin") if relative.endswith("render") else path.with_name("data.bin")
    require(digest(binary) == data["data_sha256"], f"Changed geometry {binary.name}")
    return data, binary


def read_mesh(path, row):
    with path.open("rb") as src:
        src.seek(row["offset"])
        xyz = np.fromfile(src, "<f4", 3 * row["vertices"]).reshape(-1, 3)
        faces = np.fromfile(src, "<i4", 3 * row["triangles"]).reshape(-1, 3)
    require(faces.min() >= 0 and faces.max() < len(xyz), row["name"])
    return xyz, faces


def write(path, xyz, faces, first=None, second=None):
    points = np.zeros((len(xyz), 5), "<f4")
    points[:, :3] = xyz
    if first is not None:
        points[:, 3] = first
    if second is not None:
        points[:, 4] = second
    require(np.isfinite(points).all(), "Invalid measurement")
    with path.open("wb") as out:
        out.write(struct.pack("<II", len(points), len(faces)))
        points.tofile(out)
        np.ascontiguousarray(faces, dtype="<i4").tofile(out)


def supports(rows, base, work, transform):
    quality, binary = archive("quality_mesh/render", QUALITY)
    extra = {m["index"]: m for m in quality["meshes"]}
    parts = {"bones": [], "muscle": []}
    for i, row in enumerate(rows):
        if row["layer"] in BONES or row["name"] == "Sacrum":
            parts["bones"].append(read_mesh(base, row))
        elif row["layer"].startswith("T04 "):
            points, faces = read_mesh(base, row)
            # Select whole parts by their verified rest bounds. The forearm
            # and hand pass in front of the thigh in the lateral projection.
            if points[:, 2].min() >= 975 or np.abs(points[:, 0]).max() >= 185:
                continue
            if i in extra:
                require(row["name"] == extra[i]["name"], "Subdivision order changed")
                points, faces = read_mesh(binary, extra[i])
            parts["muscle"].append((points, faces))
    xyz, polygons, n = [], [], 0
    for label, group in parts.items():
        v, f = zip(*group)
        pos = np.vstack(v)
        tri = np.vstack(
            [face + offset for face, offset in zip(f, np.cumsum([0] + [len(x) for x in v[:-1]]))]
        ).astype("<i4")
        print(label, len(group), "meshes", len(tri), "triangles", flush=True)
        if label == "muscle":
            require(len(group) == 245 and len(tri) == 4835476, "Changed lower body selection")
        if label == "muscle":
            pos = transform(pos)
        else:
            require(np.array_equal(transform(pos), pos), "Bone moved")
        write(work / (label + ".mesh"), pos, tri)
        xyz.append(pos)
        polygons.append(tri + n)
        n += len(pos)
    # Query the full triangulation, not the nearest vertex or the apparent
    # distance to a silhouette. This is an unsigned separation, not fat mass.
    return BVHTree.FromPolygons(np.vstack(xyz), np.vstack(polygons), all_triangles=True)


def limbs(skin, xyz):
    allowed = (
        "Hip bone",
        "Sacrum",
        "Femur",
        "Tibia",
        "Fibula",
        "Patella",
        "Calcaneus",
        "Cuboid",
        "Navicular",
        "Talus",
        "Metatarsal",
        "foot phalanx",
        "cuneiform",
    )
    groups = {g.index for g in skin.vertex_groups if any(key in g.name for key in allowed)}
    lower = np.array([max(v.groups, key=lambda g: g.weight).group in groups for v in skin.data.vertices])
    # A leg-only study. Omit the central pelvis from the measurement itself.
    return lower & (xyz[:, 2] <= 990) & ((xyz[:, 2] < 700) | (np.abs(xyz[:, 0]) > 42))


def anchors(xyz, fat):
    # T02 follows T09 in vertex order except for the ocular exclusions.
    ids = []
    for i, pt in enumerate(xyz):
        if len(ids) == COUNT:
            break
        if abs(np.linalg.norm(pt - fat[len(ids)]) - 1.4) <= 0.0005:
            ids.append(i)
    require(len(ids) == COUNT, "Changed T02 correspondence")
    return np.array(ids)


def subset(triangles, mask):
    faces = triangles[mask[triangles].all(axis=1)]
    ids, remap = np.unique(faces, return_inverse=True)
    return ids, remap.reshape(-1, 3)


def inspect(source, work, fit=None):
    from thigh_restore import correct

    model = json.loads(fit.read_bytes()) if fit else None

    def transform(p):
        return correct(p, model) if model else p

    manifest, base = archive("assembly/manifest", MANIFEST)
    require(digest(source) == manifest["source_sha256"], "Unknown source")
    require(work.is_relative_to(LOCAL.resolve()), "Use an ignored local folder")
    work.mkdir(parents=True, exist_ok=True)
    rows = manifest["meshes"]
    support = supports(rows, base, work, transform)
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    bl_animation.subdivision_budget()
    scene = bpy.context.scene
    scene.frame_set(240)
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    require(rig.data.pose_position == "REST" and rig["Body fat percent"] == 12, "Changed pose")
    skin = scene.objects[rows[1652]["name"]]
    data = skin.data
    mat = np.array(skin.matrix_world, dtype="<f4")
    rest = world(values(data.vertices, "co", 3), mat)
    keep = limbs(skin, rest)
    data.calc_loop_triangles()
    ids, triangles = subset(values(data.loop_triangles, "vertices", 3, "<i4"), keep)
    skin_base, _ = read_mesh(base, rows[1652])
    fat_base, fat_tri = read_mesh(base, rows[57])
    # Map the protected export back to the actual source by unique position,
    # then check every composition. Never treat fitting helper boxes as tissue.
    visible = ~values(data.attributes["Privacy region"].data, "value", 1, bool).ravel()
    # Eight leading fitting vertices and 84 appended ocular rim vertices
    # are outside the original vertex correspondence.
    require(
        visible.sum() == len(skin_base) - 92 and skin_base[-84:, 2].min() > 1500,
        "Unexpected T09 removal",
    )
    original = np.flatnonzero(visible)
    require(np.max(np.abs(rest[original] - skin_base[8:-84])) < 0.001, "Changed T09 order")
    surf = anchors(skin_base, fat_base)
    fat_ids, fat_faces = subset(fat_tri[:265461], np.pad(keep[original], (8, 84))[surf])
    require(fat_ids.min() >= 8 and fat_ids.max() < COUNT, "Unexpected T02 helpers")
    print("Leg T09 and T02", len(ids), len(fat_ids), flush=True)
    pins = json.loads((HERE.parent / "fat/baseline.json").read_bytes())["states"]
    start = sum(rows[i]["vertices"] for i in (57, 1000, 1001))
    shapes = data.shape_keys
    stats = []
    for pct in range(12, 33):
        rig["Body fat percent"] = float(pct)
        rig.update_tag()
        bpy.context.view_layer.update()
        current = rest.copy()
        for key in shapes.key_blocks:
            if key != shapes.reference_key and key.value:
                current += key.value * (
                    (values(key.data, "co", 3) - values(key.relative_key.data, "co", 3)) @ mat[:3, :3].T
                )
        fat, outer = fat_base, skin_base
        if pct > 12:
            src = LOCAL / f"fat/{pct}.bin"
            require(digest(src) == pins[str(pct)]["sha256"], "Unknown composition")
            points = np.fromfile(src, "<f4", (start + len(skin_base)) * 3).reshape(-1, 3)
            points = points[:, [0, 2, 1]] * np.array([1000, -1000, 1000], "<f4")
            fat, outer = points[: 2 * COUNT], points[start:]
        delta = float(np.linalg.norm(current[original] - outer[8:-84], axis=1).max())
        require(delta < 0.002, f"Skin position drift {pct}% {delta}")
        require(
            abs(np.linalg.norm(fat[:COUNT] - outer[surf], axis=1) - 1.4).max() < 0.001,
            "Fat does not follow the current skin",
        )
        p = transform(current[ids])
        nearest = np.array([support.find_nearest(pt)[3] for pt in p])
        movement = np.linalg.norm(p - transform(rest[ids]), axis=1)
        shell = transform(fat[fat_ids])
        thickness = np.linalg.norm(shell - transform(fat[fat_ids + COUNT]), axis=1)
        write(work / f"skin-{pct}.mesh", p, triangles, nearest, movement)
        write(work / f"fat-{pct}.mesh", shell, fat_faces, thickness)
        for lo, hi in [(80, 160), (220, 360), (430, 510), (535, 600), (670, 760), (800, 920)]:
            z = rest[ids, 2]
            z_fat = fat_base[fat_ids, 2]
            band = (lo <= z) & (z < hi)
            valid = (lo <= z_fat) & (z_fat < hi)
            stats.append(
                dict(
                    fat=pct,
                    band=[lo, hi],
                    skin=int(band.sum()),
                    shell=int(valid.sum()),
                    nearest_mm=float(np.median(nearest[band])),
                    movement_mm=float(np.median(movement[band])),
                    thickness_mm=float(np.median(thickness[valid])) if valid.any() else None,
                    max_drift_mm=delta,
                )
            )
        print(pct, "max T09 difference", delta, flush=True)
    require(digest(source) == manifest["source_sha256"], "Changed source")
    (work / "stats.json").write_text(json.dumps(stats, indent=2, allow_nan=False), encoding="utf8")


if __name__ == "__main__":
    inspect(*(Path(arg).resolve() for arg in sys.argv[1:]))
