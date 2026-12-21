"""Reconstruct both hands from the private pre-voxel donor and the approved rig.

python tools/assembly/hand_patch.py path/to/SKE/out .local/hands-qa/registered.npz

Offline dependencies are NumPy, SciPy, scikit-image, trimesh, rtree and
fast-simplification. This uses the pinned private assembly and the
skeleton-original extraction under .local. Run audit_digits.py with BlenderCLI
to check the resulting patch using the same quantised attachment weights.

The global skin closing fused some finger webs. Rebuild just the distal
surface from the registered skin, preserving the palm and wrist connection.
Coordinates are renderer axes in mm until the final conversion to metres.
This recovers comparative geometry, not individual archaeological measurements.
"""

import argparse
import json
from pathlib import Path

import fast_simplification
import numpy as np
from scipy import ndimage as ndi
from scipy.sparse import csr_matrix, diags
from scipy.sparse.csgraph import dijkstra
from scipy.spatial import cKDTree
from scipy.spatial.distance import cdist
from scipy.spatial.transform import Rotation
from skimage.measure import marching_cubes
import trimesh as tm

if __package__:
    from .check_pack import verify
    from .nail_source import _registered_skin, nail_meshes
    from .pack_detail import WEIGHT_MAX, quantize
    from .voxel_skin import inside
    from . import digit_skin as digits
else:
    from check_pack import verify
    from nail_source import _registered_skin, nail_meshes
    from pack_detail import WEIGHT_MAX, quantize
    from voxel_skin import inside
    import digit_skin as digits

LOCAL = Path(__file__).resolve().parents[2] / ".local"
PITCH = 0.65
EDGES = [[0, 1], [1, 2], [2, 0]]


def _mm(vertices):
    return vertices[:, [0, 2, 1]] * [1, 1, -1]


def _read(stream, row):
    stream.seek(row["offset"])
    vertices = np.fromfile(stream, "<f4", 3 * row["vertices"]).reshape(-1, 3)
    faces = np.fromfile(stream, "<u4", 3 * row["triangles"]).reshape(-1, 3)
    return tm.Trimesh(_mm(vertices), faces, process=False)


def _axis(vertices):
    """Distal and proximal centres of a phalanx in the hanging pose."""
    direction = np.linalg.svd(vertices - vertices.mean(0), full_matrices=False)[2][0]
    position = vertices @ (-direction if direction[1] > 0 else direction)
    low, high = np.percentile(position, [10, 90])
    return vertices[position > high].mean(0), vertices[position < low].mean(0)


def _correspondences(data, side, bones):
    """Transport the donor via the fourteen measured phalanx axes on this hand."""
    records, displace = _registered_skin(data)
    transforms = []
    with np.load(data / "raw.npz") as raw:
        for number, label in enumerate(("first", "second", "third", "fourth", "fifth"), 1):
            for part in ("distal", "middle", "proximal"):
                if number == 1 and part == "middle":
                    continue
                name = f"{part.capitalize()} phalanx of {label} finger of hand"
                key = records[name + (".l" if side == 1 else ".r")][1]
                source = raw["v" + key].astype(float)
                source = _mm(source + displace(source))
                target = bones[f"{part} hand phalanx {number}"].vertices
                a, b = _axis(source)
                x, y = _axis(target)
                u, v = a - b, x - y
                scale = np.linalg.norm(v) / np.linalg.norm(u)
                u, v = u / np.linalg.norm(u), v / np.linalg.norm(v)
                axis = np.cross(u, v)
                angle = np.arccos(np.clip(u @ v, -1, 1))
                rotation = Rotation.from_rotvec(axis * angle / max(np.linalg.norm(axis), 1e-12))
                matrix = rotation.as_matrix() @ (np.eye(3) + (scale - 1) * np.outer(u, u))
                transforms.append((cKDTree(source), matrix, b, y))
    return transforms


def _register(points, transforms):
    # Smoothly return to the original palm outside the phalanges.
    result = np.zeros_like(points, dtype=float)
    total = np.zeros(len(points))
    for tree, matrix, start, end in transforms:
        weight = np.exp(-.5 * (tree.query(points)[0] / 5.5) ** 2)
        result += weight[:, None] * ((points - start) @ matrix.T + end - points)
        total += weight
    return points + result / (total + .015)[:, None]


def _largest(mesh):
    return max(mesh.split(only_watertight=False, repair=False), key=lambda m: len(m.faces))


def _crop(mesh, side):
    v, f = mesh.vertices, mesh.faces
    region = (v[:, 0] * side > 175) & (v[:, 1] < 865) & (v[:, 1] > 625)
    hand = tm.Trimesh(v, f[region[f].all(axis=1)], process=False)
    hand.remove_unreferenced_vertices()
    return _largest(hand)


def _surface(side, donor, skin, bones, transforms):
    # Keep the grid local. Only rasterise wholly contained triangles to avoid
    # introducing false crossings at the open upper end of the wrist.
    origin = np.array([180 if side == 1 else -340, 630, -24], dtype=float)
    shape = np.ceil(np.array([160, 220, 100]) / PITCH).astype(int)

    def raster(vertices, faces):
        grid = (vertices - origin) / PITCH
        valid = ((grid >= 0) & (grid < shape)).all(1)
        return inside(vertices, faces[valid[faces].all(1)], origin, PITCH, shape)

    original = _crop(skin, side)
    source = _crop(donor, side)
    digits = tm.util.concatenate([m for k, m in bones.items() if "phalanx" in k])
    baseline = raster(original.vertices, original.faces)
    fingers = raster(_register(source.vertices, transforms), source.faces)
    solid = raster(digits.vertices, digits.faces)

    # Transition to T09 across the proximal joints, following the more
    # proximal thumb. A one-voxel local closing preserves the interdigital gaps.
    x = (origin[0] + PITCH * np.arange(shape[0])[:, None, None]) * side
    y = origin[1] + PITCH * np.arange(shape[1])[None, :, None]
    limit = 730 + 28 * np.clip((x - 285) / 15, 0, 1)
    palm = np.clip((y - limit + 12) / 18, 0, 1).astype("f4")
    fingers = ndi.binary_fill_holes(ndi.binary_closing(fingers, iterations=1))
    field = ndi.gaussian_filter(fingers.astype("f4"), 1.2 / PITCH) * (1 - palm)
    field += ndi.gaussian_filter(baseline.astype("f4"), 1.6 / PITCH) * palm
    # Support the comparative skin wherever the registered bone lies outside it.
    ball = np.linalg.norm(np.mgrid[-4:5, -4:5, -4:5], axis=0) <= 4.15
    near = ndi.maximum_filter(solid, footprint=ball).astype("f4")
    near = ndi.gaussian_filter(near, 1.5 / PITCH)
    field = ndi.gaussian_filter(1 - (1 - field) * (1 - near), .7 / PITCH)
    v, f, _, _ = marching_cubes(field, .48, allow_degenerate=False)
    mesh = _largest(tm.Trimesh(v * PITCH + origin, f))
    v, f = fast_simplification.simplify(
        mesh.vertices.copy().astype(float), mesh.faces.copy().astype("i"), target_count=25500
    )
    mesh = tm.Trimesh(v, f)
    mesh.fix_normals()
    tm.smoothing.filter_taubin(mesh, iterations=5)
    if mesh.volume < 0:
        mesh.invert()
    return mesh


def _boundary(faces):
    edges = faces[:, EDGES].reshape(-1, 2)
    _, first, counts = np.unique(np.sort(edges, axis=1), axis=0,
                                 return_counts=True, return_index=True)
    rim = edges[first[counts == 1]]
    links = dict(rim.tolist())
    if len(rim) < 3 or len(links) != len(rim) or np.any(counts > 2):
        raise ValueError("Expected a single open hand boundary")
    ring = [rim[0, 0]]
    for _ in range(len(links) - 1):
        nxt = links.get(ring[-1])
        if nxt is None or nxt in ring:
            raise ValueError("Disconnected hand boundary")
        ring.append(nxt)
    if links.get(ring[-1]) != ring[0]:
        raise ValueError("Open hand boundary")
    return np.asarray(ring)


def _bridge(points, a, b, normals):
    """Minimum-cost cyclic strip joining two unequally sampled palm rings."""
    distance = cdist(points[a], points[b])
    i, j = np.unravel_index(np.argmin(distance), distance.shape)
    a, b = np.roll(a, -i), np.roll(b, -j)
    na, nb = len(a), len(b)
    a, b = np.r_[a, a[0]], np.r_[b, b[0]]
    u, v = points[a], points[b]

    def cost(w, q, n):
        # Discourage needle triangles. Reject flipped winding even if its
        # prospective cross-edge is shorter on the inner curve of the palm.
        ab = np.diff(w, axis=0)[:, None, :]
        ac = q[None, :, :] - w[:-1, None, :]
        cross = np.cross(ab, ac)
        area = np.maximum(np.linalg.norm(cross, axis=2), 1e-6)
        squared = (ab**2).sum(2) + (ac**2).sum(2) + ((ac - ab)**2).sum(2)
        dot = (cross * n[:, None, :]).sum(2) / area
        return squared / area + np.where(dot < .4, np.inf, 200 * (1 - dot)**2)

    ca = cost(u, v, normals[a[:-1]])
    cb = cost(v, u, -normals[b[:-1]]).T
    length = cdist(u, v, "sqeuclidean")
    best = np.full((na + 1, nb + 1), np.inf)
    best[0, 0] = 0
    axis = np.zeros_like(best, dtype=bool)
    for i in range(na + 1):
        for j in range(nb + 1):
            if i == j == 0:
                continue
            along = best[i - 1, j] + ca[i - 1, j] if i else np.inf
            across = best[i, j - 1] + cb[i, j - 1] if j else np.inf
            best[i, j] = min(along, across) + length[i, j]
            axis[i, j] = along < across
    if not np.isfinite(best[-1, -1]):
        raise ValueError("Cannot attach the hand without reversing faces")
    i, j = na, nb
    faces = []
    while i + j:
        if axis[i, j]:
            faces.append([a[i - 1], a[i], b[j]])
            i -= 1
        else:
            faces.append([a[i], b[j], b[j - 1]])
            j -= 1
    return np.asarray(faces)


def _attach(side, skin, hand):
    # This cut on the approved T09 stays proximal to the donor transition
    # and gives a single outward-oriented strip on both sides.
    v, f = skin.vertices, skin.faces
    region = (v[:, 0] * side > 190) & (v[:, 1] < 794) & (v[:, 1] > 620)
    remove = np.flatnonzero(region[f].all(1))
    a = _boundary(f[remove])
    keep = hand.vertices[:, 1] < v[a, 1].min() - 1.2
    ids, tri = np.unique(hand.faces[keep[hand.faces].all(1)], return_inverse=True)
    tri = tri.reshape(-1, 3) + len(v)
    b = _boundary(tri)
    points = hand.vertices[ids]
    normals = np.vstack([skin.vertex_normals, hand.vertex_normals[ids]])
    seam = _bridge(np.vstack([v, points]), a, b, normals)
    return remove, points, np.vstack([tri, seam])


def _neighbours(points, faces, offset):
    # Mesh adjacency prevents smoothing between neighbouring fingers.
    edges = np.unique(np.sort(faces[:, EDGES].reshape(-1, 2), axis=1), axis=0)
    a, b = (edges[(edges >= offset).all(1)] - offset).T
    lengths = np.linalg.norm(points[a] - points[b], axis=1)
    graph = csr_matrix((lengths, (a, b)), shape=(len(points), len(points)))
    graph = graph + graph.T
    inverse = graph.copy()
    inverse.data = 1 / inverse.data
    return graph, diags(1 / np.asarray(inverse.sum(1)).ravel()) @ inverse


def _closest(points, triangles):
    """Closest barycentric coordinates jointly in rest and posed space."""
    a, b, c = triangles.transpose(1, 0, 2)
    u, v, q = b - a, c - a, points - a

    def dot(x, y):
        return np.einsum("ij,ij->i", x, y)

    uu, uv, vv, qu, qv = dot(u, u), dot(u, v), dot(v, v), dot(q, u), dot(q, v)
    det = uu * vv - uv**2
    s = (qu * vv - qv * uv) / np.maximum(det, 1e-12)
    t = (qv * uu - qu * uv) / np.maximum(det, 1e-12)
    weights = np.column_stack([1 - s - t, s, t])
    distance = dot(q, q) - s * qu - t * qv
    distance[(np.min(weights, axis=1) < 0) | (det < 1e-12)] = np.inf
    for i, j in EDGES:
        d = triangles[:, j] - triangles[:, i]
        r = points - triangles[:, i]
        alpha = np.clip(dot(r, d) / np.maximum(dot(d, d), 1e-12), 0, 1)
        residual = r - d * alpha[:, None]
        error = dot(residual, residual)
        choose = error < distance
        distance[choose] = error[choose]
        weights[choose] = 0
        weights[choose, i] = 1 - alpha[choose]
        weights[choose, j] = alpha[choose]
    return distance, weights


def _bind(points, source, faces, rig, pose, neighbours):
    """Find T09 support triangles whose motion also matches the captured curl."""
    ids, tri = np.unique(faces, return_inverse=True)
    original = tm.Trimesh(source[ids], tri.reshape(-1, 3), process=False)
    q, _, index = original.nearest.on_surface(points)
    bary = tm.triangles.points_to_barycentric(original.triangles[index], q).clip(0)
    bary /= bary.sum(1, keepdims=True)
    dq = (rig[ids].astype(float) @ pose.reshape(-1, 8)).reshape(-1, 2, 4)
    dq /= np.linalg.norm(dq[:, 0], axis=1)[:, None, None]
    motion = (dq[original.faces[index]] * bary[:, :, None, None]).sum(1).reshape(-1, 8)
    for _ in range(12):
        motion = .66 * (neighbours @ motion) + .34 * motion
    curl = digits.transform(points, motion.reshape(-1, 2, 4))

    # Narrow gaps can assign the two sides to the same nearest T09 vertex.
    # Prioritise matching the measured motion over the initial proximity.
    nearby = cKDTree(original.triangles_center).query(points, k=24)[1]
    anchors, weights = [], []
    for i in range(0, len(points), 512):
        candidates = original.faces[nearby[i:i + 512]]
        x = points[i:i + 512]
        y = digits.transform(x[:, None, None, :], dq[candidates])
        joint = np.concatenate([source[ids[candidates]], 60 * y], axis=-1)
        target = np.column_stack([x, 60 * curl[i:i + 512]])
        dist, w = _closest(np.repeat(target, 24, axis=0), joint.reshape(-1, 3, 6))
        best = np.arange(len(x)), np.argmin(dist.reshape(-1, 24), axis=1)
        anchors.append(candidates[best])
        weights.append(w.reshape(-1, 24, 3)[best])
    bindings = np.vstack(anchors)
    weights = np.vstack(weights).astype("<f4")
    packed = quantize(weights) / WEIGHT_MAX
    blended = (dq[bindings] * packed[:, :, None, None]).sum(1)
    return ids[bindings], weights, blended


def _repair_seam(skin, removed, points, faces, rig, pose, anchors, weights, dq):
    """Retain the original T09 movement where curl smoothing inverts a seam.

    Adjacent triangles share an edge, so a self-intersection query alone
    cannot flag a fold on the transition from a stiff wrist to a mobile palm.
    The captured walk uses the same relative curl throughout.
    """
    n = len(skin.vertices)
    seam = faces[(faces < n).any(axis=1)]
    fixed, moving = np.unique(seam[seam < n]), np.unique(seam[seam >= n]) - n
    local = np.searchsorted(np.r_[fixed, moving + n], seam)
    base = (rig[fixed].astype(float) @ pose.reshape(-1, 8)).reshape(-1, 2, 4)
    base /= np.linalg.norm(base[:, 0], axis=1)[:, None, None]
    rest = np.vstack([skin.vertices[fixed], points[moving]])

    def normals(x):
        a, b, c = x[local].transpose(1, 0, 2)
        return np.cross(b - a, c - a)

    def reversed_faces():
        attachment = np.vstack([base, dq[moving]])
        posed = digits.transform(rest, attachment)
        rotation = np.zeros_like(attachment)
        rotation[:, 0, :] = attachment[:, 0, :]
        expected = digits.transform(normals(rest), rotation[local[:, 0]])
        return (normals(posed) * expected).sum(1) <= 0

    bad = seam[reversed_faces()]
    if not len(bad):
        return
    selected = np.unique(bad[bad >= n]) - n
    ids, tri = np.unique(skin.faces[removed], return_inverse=True)
    source = tm.Trimesh(skin.vertices[ids], tri.reshape(-1, 3), process=False)
    q, _, hit = source.nearest.on_surface(points[selected])
    w = tm.triangles.points_to_barycentric(source.triangles[hit], q).clip(0)
    weights[selected] = w / w.sum(1, keepdims=True)
    anchors[selected] = ids[source.faces[hit]]
    w = quantize(weights[selected]) / WEIGHT_MAX
    rows = (rig[anchors[selected].ravel()].astype(float) @ pose.reshape(-1, 8))
    rows = rows.reshape(-1, 3, 2, 4)
    rows /= np.linalg.norm(rows[:, :, 0], axis=2)[:, :, None, None]
    dq[selected] = (rows * w[:, :, None, None]).sum(1)
    if reversed_faces().any():
        raise ValueError("Reversed wrist seam during the captured hand motion")


def _fill_concavities(skin, points, faces, graph, neighbours):
    """Carry pressure through the skin between joints without closing webs.

    Directional averaging follows the surface along each shaft. Only inward
    valleys move. Neither opposite sides of a digit nor adjacent fingers
    should contribute, even when they are close in Euclidean distance.
    """
    rows, cols, gaps = [], [], []
    for i in range(0, len(points), 256):
        block = np.arange(i, min(len(points), i + 256))
        dist = dijkstra(graph, indices=block, limit=15)
        j, k = np.nonzero(np.isfinite(dist))
        rows.append(j + i)
        cols.append(k)
        gaps.append(dist[j, k])
    rows, cols = np.concatenate(rows), np.concatenate(cols)
    kernel = np.exp(-.5 * (np.concatenate(gaps) / 9) ** 2)
    # The distal fit must taper off before the first common web. Let the
    # original registered surface carry the palm and web geometry.
    taper = np.clip((715 - points[:, 1]) / 15, 0, 1)
    for _ in range(5):
        mesh = tm.Trimesh(np.vstack([skin, points]), faces, process=False)
        n = mesh.vertex_normals[len(skin):]
        dot = (n[rows] * n[cols]).sum(1)
        weights = np.maximum(0, dot)**20 * kernel
        average = csr_matrix((weights, (rows, cols)), shape=graph.shape)
        delta = (average @ points) / np.asarray(average.sum(1)) - points
        amount = np.maximum((delta * n).sum(1), 0)
        for _ in range(3):
            amount = .6 * (neighbours @ amount) + .4 * amount
        amount *= taper
        points = points + n * amount[:, None]
    final = tm.Trimesh(np.vstack([skin, points]), faces, process=False)
    if (final.face_adjacency_angles > np.pi * .5).any():
        raise ValueError("Foldover at a recovered hand joint")
    return points


def _nails(study, side, skin, points, faces, transforms):
    mesh = tm.Trimesh(np.vstack([skin, points]), faces, process=False)
    classes = np.zeros(len(points), dtype="u1")
    plates = nail_meshes(study, side, foot=False)
    folds = nail_meshes(study, side, foot=False, fold=True)
    for (v, f), (fv, ff) in zip(plates, folds):
        plate = _register(_mm(v), transforms)
        fold = _register(_mm(fv), transforms)
        centre = plate.mean(0)
        basis = np.linalg.svd(plate - centre, full_matrices=False)[2]
        _, _, nearest = mesh.nearest.on_surface(plate)
        outward = mesh.face_normals[nearest].mean(0)
        axis = basis[-1] * np.sign(outward @ basis[-1])
        select = np.flatnonzero((np.linalg.norm(points - centre, axis=1) < 18)
                                & ((mesh.vertex_normals[len(skin):] @ axis) > .25))
        projected = (points[select] - centre) @ basis[:2].T
        plate_ids = digits.covers(projected, (plate - centre) @ basis[:2].T, f)
        fold_ids = digits.covers(projected, (fold - centre) @ basis[:2].T, ff)
        if not (plate_ids & ~fold_ids).any():
            raise ValueError("A registered nail lies outside the recovered surface")
        classes[select[plate_ids]] = 7
        classes[select[fold_ids]] = 8
    return classes


def _patch(study, side, skin, donor, bones, pose, rig, groups):
    transforms = _correspondences(study / "PSN511-tissues" / "data", side, bones)
    hand = _surface(side, donor, skin, bones, transforms)
    remove, points, faces = _attach(side, skin, hand)
    graph, neighbours = _neighbours(points, faces, len(skin.vertices))
    anchors, weights, dq = _bind(points, skin.vertices, skin.faces[remove], rig, pose, neighbours)
    rest = digits.Bones(list(bones.values()))
    posed = digits.Bones([tm.Trimesh(digits.transform(m.vertices, pose[groups[k]]), m.faces, process=False)
                    for k, m in bones.items()])
    points = digits.relax(points, dq, neighbours, rest, posed)
    points = _fill_concavities(skin.vertices, points, faces, graph, neighbours)
    _repair_seam(skin, remove, points, faces, rig, pose, anchors, weights, dq)
    classes = _nails(study, side, skin.vertices, points, faces, transforms)
    clearance = np.minimum(rest.clearance(points), posed.clearance(digits.transform(points, dq)))
    if not np.isfinite(clearance).all() or clearance.min() < 1.0:
        raise ValueError("Hand skin too close to the registered bones")
    return dict(remove=remove.astype("<u4"), points=(points / 1000).astype("<f4"),
                triangles=faces.astype("<u4"), anchors=anchors.astype("<u4"), weights=weights,
                classes=classes, clearance=(clearance / 1000).astype("<f4"))


def make_patch(study, local=LOCAL):
    assembly = local / "assembly"
    work = local / "skeleton-original"
    verify(assembly)
    rows = json.loads((assembly / "manifest.json").read_bytes())["meshes"]
    data = study / "PSN511-tissues" / "data"
    with np.load(digits.verified(data / "skinbase.npz", digits.DONOR)) as raw:
        donor = tm.Trimesh(_mm(raw["v"]), raw["f"], process=False)
    with np.load(digits.verified(work / "skin.npz", digits.GROUPS)) as raw:
        names = raw["names"].tolist()
    rig = np.load(digits.verified(work / "bound.npy", digits.BINDING), mmap_mode="r")
    # The source walk retains one relative finger curl through the cycle.
    pose = np.load(digits.verified(work / "walk.npy", digits.WALK))[0].astype(float)
    pose /= np.linalg.norm(pose[:, 0], axis=1)[:, None, None]
    patches = []
    with (assembly / "data.bin").open("rb") as stream:
        skin = _read(stream, rows[1652])
        for side, label in ((1, "left"), (-1, "right")):
            bones, groups = {}, {}
            for row in rows:
                name = row["name"]
                if (("hand phalanx" in name or "Metacarpal" in name)
                        and name.endswith(" - " + label)):
                    key = name.removesuffix(" - " + label)
                    bones[key] = _read(stream, row)
                    groups[key] = names.index(name)
            if len(bones) != 19:
                raise ValueError("Expected fourteen phalanges and five metacarpals")
            patch = _patch(study, side, skin, donor, bones, pose, rig, groups)
            tri = patch["triangles"]
            tri[tri >= len(skin.vertices)] += sum(len(p["points"]) for p in patches)
            patches.append(patch)
            print(label, len(patch["points"]), "vertices, minimum clearance (mm)",
                  round(float(patch["clearance"].min()) * 1000, 3), flush=True)
    return {key: np.concatenate([p[key] for p in patches]) for key in patches[0]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("study", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if not args.output.resolve().is_relative_to(LOCAL.resolve()):
        parser.error("Keep private hand data under .local")
    if args.output.exists():
        parser.error("Choose a new private output file")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    result = make_patch(args.study)
    with args.output.open("xb") as stream:
        np.savez(stream, **result)
