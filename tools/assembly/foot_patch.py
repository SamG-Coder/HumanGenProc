"""Recover the registered toes from the private skin before whole-body closing.

python tools/assembly/foot_patch.py path/to/SKE/out .local/feet-qa/registered.npz

Use the same offline dependencies as hand_patch.py. Verify the result with
    blender.exe tools/assembly/audit_digits.py feet .local/feet-qa/registered.npz

Source positions and voxel pitch are in Blender mm. The pose solver works in
renderer axes in mm and the final replacement uses renderer metres. This is a detail reconstruction
of the comparative model, not a measurement of the archaeological individual.
"""
import argparse
import json
from itertools import combinations
from pathlib import Path

import fast_simplification
import numpy as np
from scipy import ndimage as ndi
from scipy.sparse import coo_matrix, csgraph
from scipy.spatial import cKDTree
from skimage.measure import marching_cubes
import trimesh as tm

if __package__:
    from .check_pack import verify
    from . import digit_skin as digits
    from .nail_source import nail_meshes
    from .pack_detail import WEIGHT_MAX, quantize
    from .voxel_skin import inside
    from .walk_attachment import _project
else:
    from check_pack import verify
    import digit_skin as digits
    from nail_source import nail_meshes
    from pack_detail import WEIGHT_MAX, quantize
    from voxel_skin import inside
    from walk_attachment import _project

ROOT = Path(__file__).resolve().parents[2]
COMPOSITION = "b90c1f329d136cfe3abb24e8f8cda2e31760f4b38eef2c5262ecaeafeb0227a1"
# Work on mirrored, local copies. Bounds include a margin around both atlas
# forefeet, not hand-authored toe profiles. Rejoin before the tarsal bones.
ORIGIN = np.array([35., -220., -20.])
PITCH = 0.4
SHAPE = np.ceil((np.array([160., -96., 53.]) - ORIGIN) / PITCH).astype(int)
X, Y, Z = [np.arange(n) * PITCH + o for n, o in zip(SHAPE, ORIGIN)]
JOIN = -112.


def _read(stream, row):
    stream.seek(row["offset"])
    v = np.fromfile(stream, "<f4", 3 * row["vertices"]).reshape(-1, 3).astype(float)
    f = np.fromfile(stream, "<u4", 3 * row["triangles"]).reshape(-1, 3)
    return v, f


def _region(v, f):
    mask = ((v[:, 0] > 0) & (v[:, 1] < Y[-1] + 8) & (v[:, 2] < Z[-1] + 8))
    ids, remap = np.unique(f[mask[f].any(axis=1)], return_inverse=True)
    return v[ids], remap.reshape(-1, 3)


def _inside(v, f):
    return inside(v, f, ORIGIN, PITCH, SHAPE)


def _clefts(v, f, plates):
    """Find where neighbouring nail regions first connect on the skin mesh."""
    seeds = cKDTree(v).query([n.mean(0) for n in plates])[1]
    a, b = np.concatenate([f[:, [i, (i + 1) % 3]] for i in range(3)]).T

    def labels(cut):
        mask = (v[a, 1] <= cut) & (v[b, 1] <= cut)
        graph = coo_matrix((np.ones(mask.sum()), (a[mask], b[mask])), shape=(len(v),) * 2)
        return csgraph.connected_components(graph, directed=False)[1]

    levels = np.unique(v[:, 1])
    for j, k in zip(seeds, seeds[1:]):
        lo = np.searchsorted(levels, max(v[j, 1], v[k, 1]))
        hi = len(levels) - 1
        while hi - lo > 1:
            mid = (hi + lo) // 2
            lab = labels(levels[mid])
            if lab[j] == lab[k]:
                hi = mid
            else:
                lo = mid
        before, after = labels(levels[lo]), labels(levels[hi])
        if before[j] == before[k] or after[j] != after[k] or levels[hi] > JOIN:
            raise ValueError("Cannot locate interdigital boundary")
        yield levels[hi], v[before == before[j]], v[before == before[k]]


def _limit(bone, sign):
    # Project the inner/outer margin of each phalanx, interpolating over
    # joint gaps. The support window accounts for neighbouring cross-sections.
    rows = np.rint((bone[:, 1] - Y[0]) / PITCH).astype(int).clip(0, len(Y) - 1)
    q = np.full(len(Y), -np.inf)
    np.maximum.at(q, rows, bone[:, 0] * sign)
    ok = np.isfinite(q)
    return sign * ndi.maximum_filter1d(np.interp(Y, Y[ok], q[ok]), size=9)


def _register(components, rays):
    fields, curves = [], []
    for i, (web, medial, lateral) in enumerate(components):
        # Fit the oblique plane through the donor's facing surfaces. Its
        # slope differs between toes and varies across the two feet.
        dist, adjacent = cKDTree(lateral).query(medial)
        near = dist < 2.5
        contact = (medial[near] + lateral[adjacent[near]]) * .5
        centre = contact.mean(0)
        x, y, z = (contact - centre).T
        slope, tilt = np.linalg.lstsq(np.column_stack([y, z]), x, rcond=None)[0]
        source = centre[0] + slope * (Y - centre[1])
        left, right = _limit(rays[i], 1), _limit(rays[i + 1], -1)
        mid = (left + right) * .5
        slack = np.maximum((right - left) * .5 - 2.5, 0.)
        # Retain the donor contact line only within the available soft
        # tissue gap. End the fit at the observed common extent of the toes.
        target = np.clip(source, mid - slack, mid + slack)
        target = ndi.gaussian_filter1d(target, 4. / PITCH)
        start = max(medial[:, 1].min(), lateral[:, 1].min())
        common = (Y >= start) & (Y < web)
        src = np.interp(Y, Y[common], source[common])
        dst = np.interp(Y, Y[common], target[common])
        decay = np.clip((web + 20 - Y) / 20, 0, 1)
        fields.append((src, ndi.gaussian_filter1d(dst - src, 4. / PITCH) * decay))
        curves.append((dst, web, centre[2], tilt, np.median(dist[near]), start))

    def warp(points):
        x, y, _ = points.T
        lines = [np.interp(y, Y, line) for line, _ in fields]
        shifts = [np.interp(y, Y, offset) for _, offset in fields]
        result = points.copy()
        result[:, 0] += shifts[0]
        for i in range(1, len(fields)):
            weight = np.clip((x - lines[i-1]) / (lines[i] - lines[i-1]), 0, 1)
            result[:, 0] += (shifts[i] - shifts[i-1]) * weight
        return result

    return curves, warp

def _support(rows, stream, side):
    suffix = " - left" if side == 1 else " - right"
    flip = [side, 1, 1]
    bones, faces, tissue = [], [], []
    rays = [[] for _ in range(5)]
    count = 0
    for row in rows:
        name = row["name"]
        if row["layer"] == "Foot" and name.endswith(suffix):
            if "foot phalanx " not in name and "Metatarsal " not in name:
                continue
            v, f = _read(stream, row)
            v *= flip
            if "foot phalanx " in name:
                rays[int(name.split(" - ")[0][-1]) - 1].append(v)
            bones.append(v)
            faces.append((f if side == 1 else f[:, ::-1]) + count)
            count += len(v)
        elif row["layer"].startswith("T04 "):
            v, _ = _read(stream, row)
            v *= flip
            tissue.append(v[(v[:, 0] > 0) & (v[:, 2] < Z[-1]) & (v[:, 1] < Y[-1])])
    return np.vstack(bones), np.vstack(faces), np.vstack(tissue), [np.vstack(r) for r in rays]


def _field(skin, donor, support, curves):
    bone, tri, muscle, _ = support
    core = _inside(*_region(bone, tri))
    samples = np.rint((muscle - ORIGIN) / PITCH).astype(int)
    samples = samples[((samples >= 0) & (samples < SHAPE)).all(1)]
    core[tuple(samples.T)] = True
    # Maintain a local envelope for the registered bone and tendon surfaces.
    # 2.5 mm is a fitting margin, not a measured skin thickness.
    distance = ndi.distance_transform_edt(~core) * PITCH
    material = (distance < 2.5) | _inside(*donor)
    # Fair the ridge where a support meets the donor. Preserve its hard
    # minimum envelope before reapplying the measured toe separations.
    cover = ndi.gaussian_filter(material.astype("f"), 4.2 / PITCH)
    material = ((cover >= .38) | (distance <= 1.65)).astype("f")
    for line, web, z, tilt, separation, start in curves:
        # The effective width must span enough cells for a smooth, distinct
        # surface after filtering. Fractional coverage keeps it subvoxel.
        width = np.clip(.5 * separation + .20, 1.9 * PITCH, 2.5 * PITCH)
        runout = .42 * np.maximum(start - 1.5 - Y, 0)
        centre = (line + runout)[:, None] + tilt * np.clip(Z - z, -4, 4)
        mask = (X > centre.min() - 2) & (X < centre.max() + 2)
        distance = np.abs(X[mask, None, None] - centre)
        gap = np.maximum(distance - width, (Y - web)[:, None])
        material[mask] *= np.clip(gap / PITCH + .5, 0, 1)
    fitted = ndi.gaussian_filter(material, .84 / PITCH)
    original = ndi.gaussian_filter(_inside(*skin).astype("f"), .7 / PITCH)
    # Transition to the original T09 shell between the last web and the seam.
    first = max(web for _, web, *_ in curves) + 4
    t = np.clip((Y - first) / (JOIN - 10 - first), 0, 1).astype("f")[None, :, None]
    return fitted + (original - fitted) * t * t * (3. - 2. * t)


def _surface(field):
    # Stop a few mm short of the cut in T09. The strip between both loops
    # is triangulated against each of the two real boundaries below.
    stop = np.searchsorted(Y, JOIN - 4.)
    v, f, _, _ = marching_cubes(field[:, :stop], .46, allow_degenerate=False)
    v, f = fast_simplification.simplify(v.astype(float) * PITCH + ORIGIN,
                                       f.astype("i"), target_count=18_000)
    # The outside is the low-density side of the volume.
    return _regularize(v, f[:, ::-1].astype(int))


def _regularize(v, f):
    """Remove sub-cell slivers from marching cubes without moving the seam."""
    border = np.unique(_boundary(f))
    edges = np.vstack((f[:, :2], f[:, 1:], f[:, [2, 0]]))
    a, b = edges.T
    short = ((np.linalg.norm(v[a] - v[b], axis=1) < .8 * PITCH)
             & ~np.isin(edges, border).any(1))
    graph = coo_matrix((np.ones(short.sum()), (a[short], b[short])), shape=(len(v),) * 2)
    n, labels = csgraph.connected_components(graph, directed=False)
    pos = np.zeros((n, 3))
    np.add.at(pos, labels, v)
    pos /= np.bincount(labels)[:, None]
    triangles = labels[f]
    keep = (triangles != np.roll(triangles, 1, 1)).all(1)
    t = triangles[keep]
    a, b = np.vstack((t[:, :2], t[:, 1:], t[:, [2, 0]])).T
    graph = coo_matrix((np.ones(len(a)), (a, b)), shape=(n, n))
    graph = graph + graph.T
    shift = .35 * (graph @ pos / np.asarray(graph.sum(axis=1)) - pos)
    shift[labels[border]] = 0.
    shift *= np.minimum(1., PITCH / np.maximum(1e-9, np.linalg.norm(shift, axis=1)))[:, None]

    def normals(points):
        a, b, c = points.transpose(1, 0, 2)
        return np.cross(b - a, c - a)

    initial = normals(v[f[keep]])
    for _ in range(8):
        trial = pos + shift
        reversed_ = (normals(trial[t]) * initial).sum(1) <= 0
        if not reversed_.any():
            return trial, t
        shift[np.unique(t[reversed_])] *= .5
    raise ValueError("Face reversed during sub-cell collapse")


def _boundary(f):
    edges = np.vstack((f[:, :2], f[:, 1:], f[:, [2, 0]]))
    _, first, counts = np.unique(np.sort(edges, axis=1), axis=0,
                                  return_index=True, return_counts=True)
    if max(counts) > 2:
        raise ValueError("Non-manifold surface")
    return edges[first[counts == 1]]


def _loop(edges):
    links = dict(edges.tolist())
    if not links or len(links) != len(edges):
        raise ValueError("Inconsistent seam winding")
    chain = [min(links)]
    while chain[-1] in links:
        chain.append(links.pop(chain[-1]))
    if links or chain[0] != chain[-1]:
        raise ValueError("Unexpected number of forefoot seams")
    return np.asarray(chain[:-1])


def _join(positions, outer, inner):
    """Triangulate two oriented rings by shortest total cross-edge length."""
    a, b = positions[outer], positions[inner]
    # Choose the nearest pair to anchor the circular order.
    dist = np.linalg.norm(a[:, None, :] - b[None, :, :], axis=2)
    i, j = np.unravel_index(dist.argmin(), dist.shape)
    outer, inner = np.roll(outer, -i), np.roll(inner, -j)
    m, n = len(outer), len(inner)
    outer, inner = np.r_[outer, outer[0]], np.r_[inner, inner[0]]
    a, b = positions[outer], positions[inner]
    cost = np.linalg.norm(a[:, None, :] - b[None, :, :], axis=2)
    for i in range(m + 1):
        for j in range(n + 1):
            if i + j:
                cost[i, j] += min(cost[i - 1, j] if i else np.inf,
                                  cost[i, j - 1] if j else np.inf)
    i, j = m, n
    bridge = []
    while i + j:
        if not j or (i and cost[i - 1, j] < cost[i, j - 1]):
            bridge.append((outer[i - 1], outer[i], inner[j]))
            i -= 1
        else:
            bridge.append((outer[i], inner[j], inner[j - 1]))
            j -= 1
    return np.array(bridge)


def _stitch(v, f, replacement, offset):
    local = (v[:, 0] > 0) & (v[:, 1] < JOIN - PITCH) & (v[:, 2] < 80)
    remove = np.flatnonzero(local[f].any(1))
    part, faces = replacement
    points, crossing, kept, edges = [], {}, [], []
    # Clip incident triangles in their original order. Shared intersections
    # are keyed by undirected T09 edges so both neighbours use the same ID.
    for face in f[remove]:
        if local[face].all():
            continue
        ring = []
        entry = exit_ = None
        for i, j in zip(face, np.roll(face, -1)):
            if not local[i]:
                ring.append(i)
            if local[i] != local[j]:
                key = tuple(sorted((i, j)))
                if key not in crossing:
                    retained = j if local[i] else i
                    if v[retained, 1] <= JOIN + PITCH:
                        crossing[key] = retained
                    else:
                        crossing[key] = offset + len(part) + len(points)
                        t = (JOIN - v[i, 1]) / (v[j, 1] - v[i, 1])
                        points.append(v[i] + (v[j] - v[i]) * t)
                ring.append(crossing[key])
                if local[i]:
                    exit_ = crossing[key]
                else:
                    entry = crossing[key]
        ring = list(dict.fromkeys(ring))
        for j in range(2, len(ring)):
            kept.append((ring[0], ring[j - 1], ring[j]))
        if entry != exit_:
            edges.append((exit_, entry))
    outer, inner = _loop(np.asarray(edges)), _loop(_boundary(faces)) + offset
    points = np.vstack((part, points))
    positions = np.vstack((v, np.zeros((offset - len(v), 3)), points))
    join = _join(positions, outer, inner)
    triangles = np.vstack((faces + offset, join, kept))
    if (set(map(tuple, _boundary(triangles))) != set(map(tuple, _boundary(f[remove])))
            or 2 * (len(points) + len(np.unique(_boundary(triangles))) - 1)
            != len(triangles) + len(_boundary(triangles))):
        raise ValueError("Open or mismatched forefoot patch")
    return remove, points, triangles


def _bind(vertices, faces, points):
    # Exact nearest triangle search, with the same deterministic tie-break
    # used for the recorded garment. Restrict memory by working in tiles.
    triangles = vertices[faces]
    centres = triangles.mean(axis=1)
    radii = np.linalg.norm(triangles - centres[:, None], axis=2).max(axis=1)
    tree = cKDTree(centres)
    bounds = cKDTree(vertices[np.unique(faces)]).query(points)[0]
    chunks = []
    for i in range(0, len(points), 128):
        rows = slice(i, i + 128)
        chunks.append(_project(points[rows], bounds[rows] + 1e-9, triangles, centres, radii, tree))
    ids, weights = zip(*chunks)
    return faces[np.concatenate(ids)], np.vstack(weights)


def _classes(points, normals, graph, plates, folds):
    """Transfer each nail onto one connected, outward-facing skin region."""
    result = np.zeros(len(points), np.uint8)
    for (plate, f), (fold, ff) in zip(plates, folds):
        origin = plate.mean(0)
        _, _, basis = np.linalg.svd(plate - origin, full_matrices=False)
        axis = basis[-1] * np.sign(basis[-1, 1])
        # Projection alone can assign a plate to the underside of a
        # neighbouring toe. Bound it in depth, then use mesh connectivity.
        span = np.max(np.abs((plate - origin) @ axis)) + 2.
        near = ((normals @ axis > .2) & (np.abs((points - origin) @ axis) <= span)
                & (np.linalg.norm(points - origin, axis=1) < 18))
        indices = np.flatnonzero(near)
        projected = (points[indices] - origin) @ basis[:2].T
        patch = digits.covers(projected, (plate - origin) @ basis[:2].T, f)
        edge = digits.covers(projected, (fold - origin) @ basis[:2].T, ff)
        selected = indices[patch & ~edge]
        if not len(selected):
            raise ValueError("Missing toenail on registered skin")
        _, labels = csgraph.connected_components(graph[selected][:, selected], directed=False)
        component = labels[np.linalg.norm(points[selected] - origin, axis=1).argmin()]
        nail = selected[labels == component]
        margin = indices[edge]
        adjacent = np.asarray(graph[margin][:, nail].sum(axis=1)).ravel() > 0
        result[nail] = 7
        result[margin[adjacent]] = 8
    return result


def _features(local, rows, v, binding, motion):
    """Embed actual walk poses, 12-to-32 displacement and rest location.

    A topologically new web lies inside the old T09 mesh. Simple closest-face
    transfer can switch from dorsal to plantar skin between adjacent points.
    Smooth the expected movement and fit a sparse attachment to that motion.
    """
    if binding.shape != (len(v), 180) or motion.shape != (73, 180, 2, 4):
        raise ValueError("Expected original T09 pose rows and recorded stride")
    offset = sum(rows[i]["vertices"] for i in (57, 1000, 1001))
    hi = np.fromfile(digits.verified(Path(local) / "fat/32.bin", COMPOSITION), "<f4", len(v) * 3,
                     offset=offset * 12).reshape(-1, 3).astype(float) * 1000
    xyz = v[:, [0, 2, 1]] * [1., 1., -1.]
    out = np.zeros((len(v), 9))
    out[:, 3:6] = hi - xyz
    out[:, 6:] = xyz * .015
    ids = np.flatnonzero((v[:, 2] < 85) & (v[:, 1] < -60))
    for side in (1, -1):
        pick = ids[side * v[ids, 0] > 0]
        weights = binding[pick].astype(float)
        used = weights.max(0) > 0
        dq = (weights[:, used] @ motion[:, used].transpose(1, 0, 2, 3)
              .reshape(used.sum(), -1)).reshape(len(pick), len(motion), 2, 4)
        dq /= np.linalg.norm(dq[:, :, 0], axis=2)[:, :, None, None]
        pose = dq.reshape(len(pick), -1)
        u, s, _ = np.linalg.svd(pose - pose.mean(0), full_matrices=False)
        # Three components capture >99.97% of the variance on these feet.
        if np.sum(s[3:] ** 2) > .0003 * np.sum(s ** 2):
            raise ValueError("Unexpected forefoot motion rank")
        out[pick, :3] = u[:, :3] * s[:3] * 40.
    return ids, out


def _fair(v, faces, pts, ids, weights, local, rows, rig, motion):
    eligible, features = _features(local, rows, v, rig, motion)
    first = len(v)
    border = np.unique(faces[faces < first])
    compact = np.r_[border, first + np.arange(len(pts))]
    f = np.searchsorted(compact, faces)
    a, b = np.vstack((f[:, :2], f[:, 1:], f[:, [2, 0]])).T
    graph = coo_matrix((np.ones(len(a)), (a, b)), shape=(len(compact),) * 2)
    graph = graph + graph.T
    avg = graph.multiply(1. / np.asarray(graph.sum(axis=1))).tocsr()[len(border):]
    original = np.einsum("ij,ijk->ik", weights, features[ids])
    target = np.vstack((features[border], original))
    edited = target[len(border):]
    for _ in range(8):
        edited[:] += .62 * (avg @ target - edited)
    # Keep measured anchors at the join. Limit changes near the prior skin.
    near = np.linalg.norm(pts - np.einsum("ij,ijk->ik", weights, v[ids]), axis=1)
    edited[:] = original + (edited - original) * np.clip((near - .1) * .8, 0, 1)[:, None]

    # Compare local triples and the original face in the same feature space.
    # This leaves one ordinary three-weight binding per replacement point.
    candidates = eligible[cKDTree(v[eligible]).query(pts, k=12)[1]]
    triples = np.array(list(combinations(range(12), 3)))

    def dot(a, b):
        return np.einsum("...j,...j->...", a, b)

    for start in range(0, len(pts), 128):
        block = slice(start, start + 128)
        choices = np.concatenate((candidates[block][:, triples], ids[block, None]), 1)
        data = features[choices]
        base = data[:, :, 0]
        u, w, r = data[:, :, 1] - base, data[:, :, 2] - base, edited[block, None] - base
        uu, uw, ww, ru, rw = dot(u, u), dot(u, w), dot(w, w), dot(r, u), dot(r, w)
        det = np.maximum(1e-20, uu * ww - uw**2)
        s, t = (ru*ww - rw*uw) / det, (rw*uu - ru*uw) / det
        bary = np.stack((1 - s - t, s, t), 2).clip(0, 1)
        bary /= bary.sum(2, keepdims=True)
        error = (data * bary[..., None]).sum(2) - edited[block, None]
        best = dot(error, error).argmin(1)
        idx = np.arange(len(best)), best
        ids[block], weights[block] = choices[idx], bary[idx]


def _normals(x, faces):
    a, b, c = x[faces].transpose(1, 0, 2)
    n = np.cross(b - a, c - a)
    vn = np.zeros_like(x)
    for i in range(3):
        np.add.at(vn, faces[:, i], n)
    vn /= np.maximum(1e-12, np.linalg.norm(vn, axis=1))[:, None]
    return n, vn


def _condition(points, faces):
    """Improve poorly shaped triangles before fitting the motion envelope."""
    # Raise the area of slivers in the local tangent plane without moving
    # the boundary. The gradient is computed for each triangle corner.
    border = np.unique(_boundary(faces))
    for _ in range(8):
        n, vn = _normals(points, faces)
        ideal = vn[faces].sum(1)
        ideal /= np.maximum(1e-12, np.linalg.norm(ideal, axis=1))[:, None]
        area = (n * ideal).sum(1)
        bad = area < .1
        if not bad.any():
            break
        t = faces[bad]
        edges = points[t[:, [1, 2, 0]]] - points[t[:, [2, 0, 1]]]
        gradient = np.cross(edges, ideal[bad, None, :])
        gain = (.11 - area[bad]) / np.sum(gradient * gradient, axis=(1, 2))
        delta = np.zeros_like(points)
        np.add.at(delta, t, gradient * gain[:, None, None])
        delta[border] = 0.
        size = np.maximum(.001, np.linalg.norm(delta, axis=1))
        points += delta * np.minimum(1., .06 / size)[:, None]

    # A very sharp crease in a web can invert the inner tissue shell.
    # Move only the identified crease edges towards their two neighbours.
    mesh = tm.Trimesh(points, faces, process=False)
    pair = mesh.face_adjacency
    crease, opp = mesh.face_adjacency_edges, mesh.face_adjacency_unshared
    for _ in range(8):
        n, _ = _normals(points, faces)
        n /= np.maximum(1e-12, np.linalg.norm(n, axis=1))[:, None]
        sharp = (n[pair[:, 0]] * n[pair[:, 1]]).sum(1) < .05
        if not sharp.any():
            break
        shift = points[opp[sharp]].mean(1) - points[crease[sharp]].mean(1)
        np.add.at(points, crease[sharp], .05 * shift[:, None])


def _motion_fit(points, faces, anchors, weights, foot, rig, motion):
    """Fit to the measured peak toe extension of this side of the walk."""
    names, bones, plates, folds = foot
    _condition(points, faces)
    # The 14 phalanx tracks peak together. Find that frame relative to the
    # metatarsals rather than assuming a particular clip phase or side.
    phalanges = [group for name, group in names.items() if "foot phalanx" in name]
    base = next(group for name, group in names.items() if "Metatarsal 1" in name)
    if len(phalanges) != 14 or len(bones) != 19:
        raise ValueError("Expected fourteen phalanges and five metatarsals")
    strength = np.sum((motion[:, phalanges] - motion[:, base, None])**2, axis=(2, 3))
    peak = strength.sum(1).argmax()
    if not (strength.argmax(0) == peak).all():
        raise ValueError("Unexpected phalangeal extension tracks")
    pose = motion[peak]
    rest = digits.Bones(list(bones.values()))
    posed = digits.Bones([tm.Trimesh(digits.transform(m.vertices, pose[names[k]]), m.faces,
                                     process=False) for k, m in bones.items()])
    ids, inv = np.unique(anchors, return_inverse=True)
    q = (rig[ids].astype(float) @ pose.reshape(-1, 8)).reshape(-1, 2, 4)
    q /= np.linalg.norm(q[:, 0], axis=1)[:, None, None]
    weight = quantize(weights) / WEIGHT_MAX
    dq = (q[inv.reshape(-1, 3)] * weight[:, :, None, None]).sum(1)

    a, b = np.vstack((faces[:, :2], faces[:, 1:], faces[:, [2, 0]])).T
    graph = coo_matrix((np.ones(len(a)), (a, b)), shape=(len(points),) * 2)
    graph = graph + graph.T
    avg = graph.multiply(1. / np.asarray(graph.sum(axis=1))).tocsr()
    points = digits.relax(points, dq, avg, rest, posed)
    gap = np.minimum(rest.clearance(points), posed.clearance(digits.transform(points, dq)))
    if not np.isfinite(gap).all() or gap.min() < 1.:
        raise ValueError("Foot skin too close to the registered bones")
    mesh = tm.Trimesh(points, faces, process=False)
    if mesh.face_adjacency_angles.max() > np.pi / 2:
        raise ValueError("Creased surface on a recovered toe")
    classes = _classes(points, mesh.vertex_normals, avg, plates, folds)
    print("Toe extension frame", peak + 1, "min clearance mm", round(gap.min(), 3),
          "classes", np.bincount(classes), flush=True)
    return points, classes, gap


def _foot_sources(plates, folds, flip, warp, stream, rows, groups, side):
    def registered(meshes):
        result = []
        for v, f in meshes:
            xyz = warp(v * flip) * flip
            result.append((xyz[:, [0, 2, 1]] * [1., 1., -1.], f))
        return result

    names, bones = {}, {}
    suffix = " - left" if side == 1 else " - right"
    for row in rows:
        name = row["name"]
        if name.endswith(suffix) and ("foot phalanx " in name or "Metatarsal " in name):
            v, f = _read(stream, row)
            xyz = v[:, [0, 2, 1]] * [1., 1., -1.]
            names[name] = groups.index(name)
            bones[name] = tm.Trimesh(xyz, f, process=False)
    return names, bones, registered(plates), registered(folds)


def make_patch(study, local=ROOT / ".local"):
    """Return arrays for pack_detail.py. The original scene is read-only."""
    assembly = Path(local) / "assembly"
    verify(assembly)
    rows = json.loads((assembly / "manifest.json").read_bytes())["meshes"]
    path = Path(study) / "PSN511-tissues/data/skinbase.npz"
    work = Path(local) / "skeleton-original"
    motion = np.load(digits.verified(work / "walk.npy", digits.WALK))[:-1].astype(float)
    rig = np.load(digits.verified(work / "bound.npy", digits.BINDING), mmap_mode="r")
    with np.load(digits.verified(work / "skin.npz", digits.GROUPS)) as source:
        groups = source["names"].tolist()
    with np.load(digits.verified(path, digits.DONOR)) as data:
        donor_v, donor_f = data["v"].astype(float), data["f"]
    results, feet = [], []
    with (assembly / "data.bin").open("rb") as stream:
        skin_v, skin_f = _read(stream, rows[1652])
        offset = len(skin_v)
        for side in (1, -1):
            flip = np.array([side, 1, 1])
            v = skin_v * flip
            skin = _region(v, skin_f if side == 1 else skin_f[:, ::-1])
            donor = _region(donor_v * flip, donor_f if side == 1 else donor_f[:, ::-1])
            plates = nail_meshes(study, side)
            folds = nail_meshes(study, side, fold=True)
            nails = [p * flip for p, _ in plates]
            support = _support(rows, stream, side)
            curves, warp = _register(_clefts(*donor, nails), support[3])
            field = _field(skin, (warp(donor[0]), donor[1]), support, curves)
            remove, points, faces = _stitch(v, skin_f if side == 1 else skin_f[:, ::-1],
                                            _surface(field), offset)
            # Both the surface delta and the recorded pose use T09 barycentrics.
            foot = (v[:, 0] > 0) & (v[:, 1] < JOIN + 30) & (v[:, 2] < 80)
            anchor, weights = _bind(v, skin_f[foot[skin_f].any(1)], points)
            feet.append(_foot_sources(plates, folds, flip, warp, stream, rows, groups, side))
            xyz = points * flip
            results.append({
                "remove": remove.astype("<u4"),
                "points": (xyz[:, [0, 2, 1]] / [1000, 1000, -1000]).astype("<f4"),
                "anchors": anchor.astype("<u4"),
                "weights": weights.astype("<f4"),
                "triangles": (faces if side == 1 else faces[:, ::-1]).astype("<u4"),
            })
            offset += len(points)
            print("Side", side, "webs mm", np.round([c[1] for c in curves], 2), flush=True)
    combined = {k: np.concatenate([r[k] for r in results]) for k in results[0]}
    pts = combined["points"][:, [0, 2, 1]] * [1000., -1000., 1000.]
    anchors, weights = combined["anchors"], combined["weights"]
    _fair(skin_v, combined["triangles"], pts, anchors, weights, local, rows, rig, motion)
    start = 0
    labels, distances = [], []
    for region, state in zip(results, feet):
        block = slice(start, start + len(region["points"]))
        f = region["triangles"].astype(int) - len(skin_v) - start
        faces = f[(f >= 0).all(1)]
        points = combined["points"][block].astype(float) * 1000
        points, classes, gap = _motion_fit(points, faces, anchors[block], weights[block],
                                           state, rig, motion)
        combined["points"][block] = points / 1000.
        labels.append(classes)
        distances.append(gap)
        start = block.stop
    combined["classes"] = np.concatenate(labels)
    combined["clearance"] = (np.concatenate(distances) / 1000.).astype("<f4")
    return combined


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("study", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    local = ROOT / ".local"
    if not args.output.resolve().is_relative_to(local.resolve()):
        parser.error("Use the ignored .local directory for private data")
    patch = make_patch(args.study, local)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open("xb") as out:
        np.savez(out, **patch)


if __name__ == "__main__":
    main()
