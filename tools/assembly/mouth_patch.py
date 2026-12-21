"""Extract a lip seam and a closed oral lining from the private assembly.

This preserves the source skin and emits a separate replacement patch. The exposed lip
crease and both lip ridges come from frontal sections of T09. The interior
is an estimate guided by the dental arches and tongue.

Run from the repository root
    python tools/assembly/mouth_patch.py
"""

import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass
import json
from pathlib import Path

import numpy as np

if __package__:
    from .check_pack import ROOT, verify
    from .pack_detail import check_triangles, require
else:
    from check_pack import ROOT, verify
    from pack_detail import check_triangles, require


def sources(folder):
    """Verified local Blender meshes, reordered to engine axes in mm."""
    verify(folder)
    meshes = json.loads((folder / "manifest.json").read_bytes())["meshes"]
    records = {mesh["name"]: mesh for mesh in meshes}

    def read(entry):
        with (folder / "data.bin").open("rb") as f:
            f.seek(entry["offset"])
            points = np.fromfile(f, "<f4", 3 * entry["vertices"]).reshape(-1, 3)
            faces = np.fromfile(f, "<u4", 3 * entry["triangles"]).reshape(-1, 3)
        return points[:, [0, 2, 1]] * np.array([1., 1., -1.]), faces

    skin = meshes[1652]
    require(skin["layer"].startswith("T09 ") and skin["vertices"] == 134_709, "Wrong T09 skin")
    v, f = read(skin)
    teeth = [read(records[f"Tooth {i:02}"])[0] for i in range(1, 33)]
    tongue, _ = read(records["Tongue"])
    return v, f, np.vstack(teeth[:16]), np.vstack(teeth[16:]), tongue


def edges(faces):
    return np.vstack([faces[:, [0, 1]], faces[:, [1, 2]], faces[:, [2, 0]]])


@dataclass
class Profile:
    x: np.ndarray
    seam: np.ndarray
    lower: np.ndarray
    upper: np.ndarray
    width: float

    def height(self, x):
        return np.interp(x, self.x, self.seam)


def lip_profile(v, faces, mid, radius):
    """Intersect skin edges with parasagittal planes and trace the recess.

    The midline lower incisors locate the search window. Each crease point
    is the most recessed point between the two ridges. Stop at the loss of
    lower-lip relief near the oral commissures.
    """
    pairs = np.unique(np.sort(edges(faces), axis=1), axis=0)
    a, b = v[pairs].transpose(1, 0, 2)
    lengths = np.linalg.norm(a - b, axis=1)
    require(len(lengths) and (lengths > 0).any(), "Missing frontal skin")
    step = float(np.median(lengths)) / 2
    require(0 < step <= radius / 4, "Unusable frontal sampling")
    positions = np.arange(-int(radius / step), int(radius / step) + 1) * step
    grooves, lower, upper, relief = [], [], [], []
    for x in positions:
        cross = (a[:, 0] <= x) != (b[:, 0] <= x)
        start, change = a[cross], b[cross] - a[cross]
        points = start + change * ((x - start[:, 0]) / change[:, 0])[:, None]
        near = points[np.abs(points[:, 1] - mid) < 5]
        require(len(near) > 0, "Missing mouth section")
        crease = near[np.argmin(near[:, 2])]
        lo = points[(points[:, 1] < crease[1]) & (points[:, 1] >= mid - 12)]
        hi = points[(points[:, 1] > crease[1]) & (points[:, 1] <= mid + 13)]
        require(len(lo) and len(hi), "Missing lip ridges")
        low = lo[np.argmax(lo[:, 2])]
        high = hi[np.argmax(hi[:, 2])]
        grooves.append(crease[1])
        lower.append(low[1])
        upper.append(high[1])
        relief.append(low[2] - crease[2])

    # Average over a few source edges to reject triangles spanning a plane
    # almost tangentially. This only selects where to split existing faces.
    def smooth(y):
        return np.convolve(np.pad(y, 3, mode="edge"), np.array([1, 2, 3, 4, 3, 2, 1]) / 16, "valid")

    prominence = smooth(relief)
    interior = prominence > np.median(prominence[np.abs(positions) <= radius / 2]) / 2
    require(interior.any(), "Cannot locate both mouth corners")
    left, right = positions[interior][[0, -1]]
    width = min(-left, right)
    require(width > radius / 2, "Cannot locate both mouth corners")
    return Profile(positions, smooth(grooves), smooth(lower), smooth(upper), width)


@dataclass
class Cut:
    edge: tuple
    ratio: float
    point: np.ndarray


def seam_path(v, f, ids, profile):
    """Order crossings by shared edges, not by distance between vertices."""
    signed = v[:, 1] - profile.height(v[:, 0])
    # Near-coincident cuts otherwise produce slivers smaller than one
    # quantised jaw-weight step at full opening. Keep the sign of each
    # sample and the same cut on every incident edge. This changes only
    # the subdivision of the face, never the original closed surface.
    signed = np.copysign(np.maximum(np.abs(signed), 0.01), signed)
    cuts, neighbors, segments = {}, defaultdict(list), {}
    for index in ids:
        face = tuple(map(int, f[index]))
        crossed = []
        for a, b in zip(face, face[1:] + face[:1]):
            if (signed[a] > 0) == (signed[b] > 0):
                continue
            edge = tuple(sorted((a, b)))
            if edge not in cuts:
                i, j = edge
                t = signed[i] / (signed[i] - signed[j])
                cuts[edge] = Cut(edge, t, v[i] + (v[j] - v[i]) * t)
            crossed.append(edge)
        if crossed:
            first, last = crossed
            neighbors[first].append(last)
            neighbors[last].append(first)
            segments[first, last] = segments[last, first] = int(index)

    require(cuts, "No traversable mouth crease")
    start = min(cuts, key=lambda edge: cuts[edge].point[0])
    path = [start]
    while True:
        following = [edge for edge in neighbors[path[-1]] if len(path) == 1 or edge != path[-2]]
        if not following:
            break
        require(len(following) == 1 and len(path) <= len(cuts), "Non-simple mouth section")
        path.append(following[0])

    x = np.array([cuts[edge].point[0] for edge in path])
    first = int(np.argmin(abs(x + profile.width)))
    last = int(np.argmin(abs(x - profile.width)))
    require(0 < first < last < len(path) - 1, "Incomplete mouth section")
    require(np.all(np.diff(x[first:last + 1]) > 0), "Folded mouth profile")
    selected = [cuts[edge] for edge in path[first:last + 1]]
    removed = [segments[path[i], path[i + 1]] for i in range(first - 1, last + 1)]
    return selected, removed, signed


def measure(v, f, upper, lower):
    mid = lower[abs(lower[:, 0]) < 5, 1].max()
    radius = np.max(abs(upper[:, 0]))
    front = min(upper[:, 2].max(), lower[:, 2].max())
    local = (abs(v[:, 0]) <= radius + 3) & (abs(v[:, 1] - mid) < 17) & (v[:, 2] >= front)
    ids = np.flatnonzero(local[f].any(axis=1))
    profile = lip_profile(v, f[ids], mid, radius)
    cuts, remove, signed = seam_path(v, f, ids, profile)
    return profile, cuts, remove, signed


def oriented_boundary(faces):
    """Cancel opposite internal edges, retaining directed boundary edges."""
    directed = Counter(map(tuple, edges(np.asarray(faces))))
    return directed - Counter({(b, a): n for (a, b), n in directed.items()})


def split_triangle(face, cut_ids, signed, positions):
    """Insert one terminal vertex or clip both sides of the slit in source order."""
    face = tuple(map(int, face))
    crossings = [cut_ids.get(tuple(sorted((a, b)))) for a, b in zip(face, face[1:] + face[:1])]
    if crossings.count(None) == 2:
        i = next(i for i, pair in enumerate(crossings) if pair is not None)
        left, right = crossings[i]
        require(left == right, "The slit must close at a shared corner")
        opposite = face[(i + 2) % 3]
        return [(face[i], left, opposite), (left, face[(i + 1) % 3], opposite)]

    require(crossings.count(None) == 1, "Expected two cuts in an interior face")
    triangles = []
    for side, upper in enumerate((True, False)):
        polygon = []
        for vertex, pair in zip(face, crossings):
            if (signed[vertex] > 0) == upper:
                polygon.append(vertex)
            if pair is not None:
                polygon.append(pair[side])
        if len(polygon) == 4:
            # A cut may pass within micrometres of a vertex. Pick the
            # diagonal with the best worst triangle quality.
            p = positions[polygon]
            ab = np.roll(p, -1, axis=0) - p
            bc = np.roll(ab, -1, axis=0)
            area = np.linalg.norm(np.cross(ab, bc), axis=1)
            quality = area / np.sum(ab**2 + bc**2 + (ab + bc)**2, axis=1)
            if min(quality[::2]) < min(quality[1::2]):
                polygon = polygon[1:] + polygon[:1]
        for i in range(1, len(polygon) - 1):
            triangles.append((polygon[0], polygon[i], polygon[i + 1]))
    return triangles


def bridge(high, low):
    """Connect the profile chains. Both can share their first and last point."""
    require(len(high) == len(low), "Mismatched lip contours")
    for i in range(len(high) - 1):
        a, b = high[i], high[i + 1]
        c, d = low[i + 1], low[i]
        if b != c:
            yield b, a, c
        if a != d:
            yield a, d, c


def arch_at(verts, x):
    """Anterior envelope of each dental arch sampled in transverse sections."""
    half_span = np.median(np.diff(x))
    edges_x = np.arange(np.floor(x.min()) - 1, np.ceil(x.max()) + 2)
    samples = []
    for centre in edges_x:
        band = np.abs(verts[:, 0] - centre) <= max(half_span, 1.)
        require(band.any(), "Incomplete dental arch")
        samples.append(verts[band, 2].max())
    return np.interp(x, edges_x, samples)


def lining(profile, seam, upper, lower, tongue):
    """Estimate an enclosed vestibule from the teeth, tongue and lip ridges.

    Reflect the measured outer lip heights into the lining at the anterior
    dental margin. Return behind the front teeth to the tongue's mid-depth.
    Profiles share both lateral endpoints, leaving no side openings.
    """
    x, y, z = seam.T
    u = (x - x[0]) / (x[-1] - x[0])
    taper = np.sqrt(np.clip(4 * u * (1 - u), 0., 1.))
    arch = np.maximum(arch_at(upper, x), arch_at(lower, x))
    back = (tongue[:, 2].max() + tongue[:, 2].min()) / 2
    require(np.all((back < arch) & (arch < z)), "Unordered oral depth references")
    top = y + taper * (np.interp(x, profile.x, profile.upper) - y)
    bottom = y + taper * (np.interp(x, profile.x, profile.lower) - y)
    require(np.all(top[1:-1] > bottom[1:-1]), "Crossed oral profiles")
    for depth in (arch, np.full_like(z, back)):
        yield np.column_stack((x, top, depth)), np.column_stack((x, bottom, depth))


def build(v, f, upper, lower, tongue):
    profile, path, remove, signed = measure(v, f, upper, lower)
    points, classes, anchors, weights = [], [], [], []

    def insert(i, point, kind):
        a, b = path[i].edge
        c = next(int(j) for j in f[remove[i]] if j not in (a, b))
        ratio = path[i].ratio
        index = len(v) + len(points)
        anchors.append((a, b, c))
        weights.append((1. - ratio, ratio, 0.))
        points.append(point)
        classes.append(kind)
        return index

    def pair(i, high, low, first_class):
        if i == 0 or i == len(path) - 1:
            require(np.array_equal(high, low), "Open mouth corner")
            shared = insert(i, high, 0 if first_class == 1 else first_class)
            return shared, shared
        return insert(i, high, first_class), insert(i, low, first_class + 1)

    seam = np.array([cut.point for cut in path])
    nodes = [pair(i, p, p, 1) for i, p in enumerate(seam)]
    cut_ids = {cut.edge: edge for cut, edge in zip(path, nodes)}
    positions = np.vstack((v, points))
    faces = []
    for index in remove:
        faces.extend(split_triangle(f[index], cut_ids, signed, positions))
    top, bottom = zip(*nodes)
    for high, low in lining(profile, seam, upper, lower, tongue):
        next_top, next_bottom = zip(*(pair(i, h, l, 3) for i, (h, l) in enumerate(zip(high, low))))
        faces.extend(bridge(top, next_top))
        faces.extend(bridge(next_bottom, bottom))
        top, bottom = next_top, next_bottom
    faces.extend(bridge(top, bottom))

    # Replace only triangles crossed by the seam. Matching directed edges
    # ensure adjacent untouched T09 faces retain every original connection.
    patch = dict(remove=np.array(remove, dtype="<u4"),
                 triangles=np.array(faces, dtype="<u4"),
                 anchors=np.array(anchors, dtype="<u4"),
                 weights=np.array(weights, dtype="<f4"),
                 points=(np.array(points, dtype=np.float64) / 1000).astype("<f4"),
                 classes=np.array(classes, dtype="u1"))
    check_triangles(patch["triangles"], f, patch["remove"])
    require(oriented_boundary(f[remove]) == oriented_boundary(faces), "Inconsistent patch boundary")
    return patch


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rest", type=Path, default=ROOT / ".local/assembly")
    parser.add_argument("--output", type=Path, default=ROOT / ".local/mouth-source/patch.npz")
    args = parser.parse_args()
    try:
        patch = build(*sources(args.rest))
        args.output.parent.mkdir(parents=True, exist_ok=True)
        with args.output.open("xb") as stream:
            np.savez(stream, **patch)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    print(f"T09 mouth: {len(patch['remove'])} triangles split, {len(patch['points'])} vertices, "
          f"{len(patch['triangles'])} replacement triangles")


if __name__ == "__main__":
    main()
