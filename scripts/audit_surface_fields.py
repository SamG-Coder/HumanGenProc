"""Audit fixed raw GPU pages before and after the Blender shading import.

Run from the project root with Python and NumPy. The two bakes must be raw
outputs of human-studio-bake. Only aggregate statistics leave the private
files. Editable layers have no fixed pages and are audited separately.
"""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path

import numpy as np

from layer_crosswalk import (BONES, EDIT_IDS, EDIT_LAYERS, ROOT, digest, pinned,
                             require, source_draws, upgraded, xyz)

LOCAL = ROOT / ".local"
BASELINE = {
    "viewport": "3d82cf2a4c40667dfe29bd8b6b7aa12598e5ee15792a69282efaaa80149672b6",
    "full": "f4dcc5d2193a0ccf1965c72a4d56f4fc0cff9094944837266a11c6bfb6bcff61",
}
NORMALS = "ecb90d9fe70fa7815a0d6f3df3845380e12f1a92a7667554360d732f7b789575"
LIMBUS = "fc6f3fac317d61159caa1d96d9f6c71e8ff266b1a53a6a20245bee6d01958b39"
THRESHOLDS = (5, 15, 30, 90)


def checked(path, sha):
    require(digest(path) == sha, f"Unexpected reference data in {path}")
    return np.memmap(path, mode="r", dtype="u1")


def references(fields):
    base_file = LOCAL / "assembly/manifest.json"
    render_file = LOCAL / "quality_mesh/render.json"
    sha = pinned(base_file, "assembly/src/lib.rs")
    pinned(render_file, "assembly/src/quality.rs")
    base = json.loads(base_file.read_bytes())
    render = json.loads(render_file.read_bytes())
    require(sha == render["base_manifest_sha256"] and base["source_sha256"] == render["source_sha256"],
            "Mismatched Blender references")
    buffers = (checked(base_file.with_name("data.bin"), base["data_sha256"]),
               checked(render_file.with_name("render.bin"), render["data_sha256"]))
    normals = checked(fields / "normals.bin", NORMALS).view("<f4").reshape(-1, 3)
    opacity = checked(fields / "limbus.bin", LIMBUS)
    meshes = base["meshes"]
    offset = eye = 0
    for i, mesh in enumerate(meshes):
        require((i in EDIT_IDS) == (mesh["layer"][:3] in EDIT_LAYERS), "Editable IDs changed")
        if i in EDIT_IDS:
            continue
        n = mesh["vertices"]
        mesh["normal"] = normals[offset:offset + n]
        offset += n
        if mesh["layer"].startswith("T12 "):
            mesh["opacity"] = opacity[eye:eye + n]
            eye += n
    require(offset == len(normals) and eye == len(opacity), "Field length mismatch")
    return {"viewport": meshes, "full": upgraded(meshes, render["meshes"])}, buffers


def pages(before, after, level, layer, chunks, revised):
    for i, old in enumerate(chunks):
        if old["pages"][0]["layer"] != layer:
            continue
        filename = f"{level}-{i:03}.bin"
        new = revised[i]
        require(old["pages"] == new["pages"] and old["bytes"] == new["bytes"],
                f"Page boundaries, bounds or layers changed in {filename}")
        buffers = []
        for folder, chunk in ((before, old), (after, new)):
            data = (folder / filename).read_bytes()
            require(len(data) == chunk["bytes"] and hashlib.sha256(data).hexdigest() == chunk["sha256"],
                    f"Corrupt raw chunk {folder / filename}")
            buffers.append(data)
        offset = 0
        for page in old["pages"]:
            n, t = page["vertices"], page["triangles"]
            require(page["layer"] == layer, f"Mixed layers in {filename}")
            start = offset + 24 * n
            end = start + ((t * 6 + 3) & ~3)
            require(buffers[0][start:end] == buffers[1][start:end], f"Index or padding drift in {filename}")
            ids = np.frombuffer(buffers[0], "<u2", 3 * t, start).reshape(-1, 3)
            require(ids.max() < n, f"Out-of-range index in {filename}")
            a, b = (np.frombuffer(raw, "u1", n * 24, offset).reshape(-1, 24) for raw in buffers)
            # 12..14 are normal components, 15 padding. T12 alone uses 23 for opacity.
            stop = 23 if layer == 22 else 24
            require(np.array_equal(a[:, :12], b[:, :12]) and np.array_equal(a[:, 15:stop], b[:, 15:stop]),
                    f"Position, padding, colour or material changed in {filename}")
            yield a, b, ids, page["transparent"]
            offset = end
        require(offset == old["bytes"], f"Trailing data in {filename}")


def draw_arrays(group, buffers):
    """Flatten one draw's source records before any page or material splits."""
    points, normals, triangles, opacity = [], [], [], []
    offset = 0
    for mesh in group:
        n, t, pos = mesh["vertices"], mesh["triangles"], mesh["offset"]
        data = buffers[int("index" in mesh)]
        points.append(xyz(data, pos, n))
        ids = np.frombuffer(data, "<u4", t * 3, pos + n * 12).reshape(-1, 3)
        require(ids.max() < n, "Invalid reference topology")
        triangles.append(ids + offset)
        offset += n
        if "index" in mesh:
            # Render replacements store world normals after material slots.
            start = pos + n * 12 + t * 16 + mesh["polygons"] * 4
            world = np.frombuffer(data, "<f4", 3 * n, start).reshape(-1, 3)
            canonical = world[:, [0, 2, 1]]
            canonical[:, 2] *= -1
            normals.append(canonical)
        else:
            normals.append(mesh["normal"])
        if "opacity" in mesh:
            opacity.append(mesh["opacity"])
    return (np.concatenate(points), np.concatenate(normals), np.concatenate(triangles),
            np.concatenate(opacity) if opacity else None)


def snorm8(vectors):
    # Match Rust's f32 multiplication and round-away-from-zero at exact ties.
    scaled = vectors * np.float32(127)
    return np.copysign(np.floor(np.abs(scaled).astype("f8") + 0.5), scaled).astype("i1")


def angles(packed, reference):
    a = packed.astype("f8")
    b = reference.astype("f8")
    length = np.linalg.norm(a, axis=1) * np.linalg.norm(b, axis=1)
    usable = length > 0
    cosine = np.einsum("ij,ij->i", a, b)[usable] / length[usable]
    return np.degrees(np.arccos(np.clip(cosine, -1., 1.)))


def compare_draw(group, buffers, parts, stats):
    positions, reference, triangles, opacity = draw_arrays(group, buffers)
    expected = snorm8(reference)
    previous = np.zeros_like(expected)
    seen = np.zeros(len(reference), dtype=bool)
    offset = 0
    # Writer::push reverses whole pages within a draw. Corner order is stable.
    for old, new, ids, _ in reversed(parts):
        source = triangles[offset:offset + len(ids)]
        offset += len(ids)
        local = np.full(len(new), -1, dtype="i4")
        local[ids] = source
        require(local.min() >= 0 and np.array_equal(local[ids], source), "Invalid page-to-source mapping")
        require(np.array_equal(new[:, :12], positions[local].view("u1")), "Source position drift")
        a = old[:, 12:15].view("i1")
        b = new[:, 12:15].view("i1")
        require(np.array_equal(b, expected[local]), "New normal differs from Blender")
        require(np.array_equal(a[seen[local]], previous[local[seen[local]]]), "Inconsistent baseline seam")
        previous[local] = a
        require(np.array_equal(a, previous[local]), "Inconsistent baseline material splits")
        seen[local] = True
        stats.update(pages=1, packed=len(new), triangles=len(ids),
                     changed_packed=int(np.count_nonzero(np.any(a != b, axis=1))))
        if opacity is not None:
            require(np.all(new[:, 19] == 5) and np.array_equal(new[:, 23], opacity[local]),
                    "T12 opacity differs from Blender")
            stats.update(opacity=len(new), changed_opacity=int(np.count_nonzero(old[:, 23] != new[:, 23])))
    require(offset == len(triangles), "Incorrect draw size")
    # Count each original vertex once, independent of GPU page and slot duplicates.
    stats.update(used=int(seen.sum()), unused=int((~seen).sum()),
                 changed_source=int(np.count_nonzero(np.any(previous[seen] != expected[seen], axis=1))))
    for label, packed in (("before", previous), ("after", expected)):
        error = angles(packed[seen], reference[seen])
        stats[label + "_undefined"] += int(seen.sum()) - len(error)
        for degrees in THRESHOLDS:
            stats[f"{label}_gt{degrees}"] += int(np.count_nonzero(error > degrees))


def audit_level(before, after, level, meshes, buffers):
    first = before / f"{level}.json"
    require(digest(first) == BASELINE[level], "Use the pinned uncompressed v1 baseline")
    old = json.loads(first.read_bytes())
    new = json.loads((after / first.name).read_bytes())
    require(old["version"] == 1 and new["version"] == 2 and new["lod"] == level
            and new["inventory"] == old["inventory"] and len(old["chunks"]) == len(new["chunks"]),
            f"Unexpected {level} bake layout or inventory")
    layers, total, bones = {}, Counter(), Counter()
    for bit, layer in enumerate(old["inventory"]["layers"]):
        name = layer["name"]
        stream = pages(before, after, level, bit, old["chunks"], new["chunks"])
        if name[:3] in EDIT_LAYERS:
            require(next(stream, None) is None, "Editable geometry in fixed stream")
            continue
        group = [m for m in meshes if m["layer"] == name]
        draws, unused = source_draws(group, buffers)
        stats = Counter()
        start = 0
        for count, transparent, _, _ in draws:
            parts = []
            size = 0
            while size < count:
                page = next(stream, None)
                require(page is not None and page[3] == transparent, f"Missing or reordered page in {name}")
                parts.append(page)
                size += len(page[2])
            end = start
            while count > 0:
                count -= group[end]["triangles"]
                end += 1
            require(count == 0, f"Source draw crosses mesh boundary in {name}")
            compare_draw(group[start:end], buffers, parts, stats)
            start = end
        require(next(stream, None) is None and start == len(group) and stats["unused"] == unused,
                f"Missing or extra geometry in {name}")
        require(stats["used"] + unused == layer["vertices"] and stats["triangles"] == layer["triangles"],
                f"Source inventory mismatch in {name}")
        layers[name] = stats
        total.update(stats)
        if BONES & (1 << bit):
            bones.update(stats)
    require(total["pages"] == sum(len(c["pages"]) for c in old["chunks"])
            and total["opacity"] == 25_088, "Incomplete page or opacity audit")
    return {"layers": layers, "all": total, "bones": bones}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", type=Path, default=LOCAL / "rust-current-audit/bake")
    parser.add_argument("--after", type=Path, default=LOCAL / "oracle-raw/bake")
    parser.add_argument("--fields", type=Path, default=LOCAL / "fields-audit")
    args = parser.parse_args()
    levels, buffers = references(args.fields)
    report = {level: audit_level(args.before, args.after, level, meshes, buffers)
              for level, meshes in levels.items()}
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
