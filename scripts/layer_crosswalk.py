"""Audit the two Rust bakes against private Blender exports, writing only aggregate tables."""

import argparse
import csv
import hashlib
import json
import re
import zipfile
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DOC = ROOT / "docs/layer-crosswalk.md"
EDIT_IDS = (57, 1000, 1001, 1652)
EDIT_LAYERS = {"T02", "T09", "T11"}
LIMIT = 32 * 1024 * 1024
# Mirror Layers::from_inventory in crates/host/src/camera.rs.
BONES = ((1 << 11) - 1) | (3 << 23)
PRESETS = {
    "all": (1 << 26) - 1,
    "skeleton": BONES,
    "muscles": BONES | (0b1101 << 11),
    "organs": 15 << 15,
    "skin": (1 << 19) | (1 << 21) | (1 << 22) | (1 << 25),  # T09, T11, T12 and hair
}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def pinned(path, rust):
    # The reference, bake manifests and editable payload are pinned independently.
    sha = digest(path)
    require(f'"{sha}"' in (ROOT / "crates" / rust).read_text(encoding="utf8"),
            f"{path.name} differs from the Rust pin")
    return sha


def read_csv(name):
    with (ROOT / name).open(encoding="utf8", newline="") as src:
        return list(csv.DictReader(src))


def table(headers, rows):
    def line(cells):
        require(len(cells) == len(headers), "Wrong table width")
        return "| " + " | ".join(f"{x:,}" if type(x) is int else x for x in cells) + " |"

    return "\n".join([line(headers), line(["---"] * len(headers)), *map(line, rows)])


def topology(meshes):
    return tuple(sum(m[k] for m in meshes) for k in ("vertices", "triangles"))


def upgraded(meshes, patches):
    full = meshes.copy()
    last = -1
    for patch in patches:
        i = patch["index"]
        require(last < i < len(meshes), "Duplicate or unordered render mesh")
        require(all(patch[k] == meshes[i][k] for k in ("name", "layer", "materials")),
                "Render replacement changed identity or slot order")
        require(patch["layer"][:3] in {"T04", "T05", "T08"}, "Unexpected render layer")
        full[i] = patch
        last = i
    return full


def groom_table(hair):
    rows = read_csv("research/hair.csv")
    pools = {r["region"]: r for r in rows}
    require(len(rows) == len(pools) == 22 and [h["name"] for h in hair] == sorted(pools),
            "Groom regions missing, repeated or reordered")
    source = (ROOT / "crates/life/src/hair.rs").read_text(encoding="utf8")
    regions = re.findall(r'name:\s*"([^"]+)",\s*active:\s*([\d_]+),\s*points:\s*(\d+)', source)
    controls = {name: (i, int(n), int(p)) for i, (name, n, p) in enumerate(regions)}
    require(len(controls) == len(regions) == 19, "Missing or duplicated hair control")
    result = []
    for i, h in enumerate(hair):
        name, n, p = h["name"], h["strands"], h["points"]
        r = pools[name]
        require((n, p) == (int(r["active"]), int(r["points"])), "Groom count mismatch")
        if n:
            require(name in controls and controls[name][1:] == (n, p), "Rust hair control mismatch")
            control = str(controls[name][0])
        else:
            require(name in {"Cheeks", "Jaw and chin", "Upper lip"}, "Unexpected dormant region")
            control = "beard"
        result.append([str(i), name, control, int(r["pool"]), n, p, n * p, 2 * n * p, 2 * n * (p - 1)])
    totals = [sum(r[i] for r in result) for i in (3, 4, 6, 7, 8)]
    result.append(["", "Total", "", *totals[:2], "varies", *totals[2:]])
    return table(["Bank", "Region", "Control", "Pool", "Active", "Points each", "Points", "Ribbon V", "Ribbon T"],
                 result)


def source_table(path, base):
    import bpy

    source = path.resolve()
    require(digest(source) == base["source_sha256"], "Unexpected Blender source")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    scene = bpy.context.scene
    rig, = (o for o in scene.objects if o.type == "ARMATURE")
    require(bpy.app.version_string == "5.4.0 Alpha" and scene.frame_current == 240
            and rig.data.pose_position == "REST" and rig["Body fat percent"] == 12,
            "Wrong Blender build or scene state")
    graph = bpy.context.evaluated_depsgraph_get()
    raw, rows = [], []
    stacks = {"T02": ["ARMATURE", "NODES", "DISPLACE", "SOLIDIFY"],
              "T09": ["NODES"] * 4 + ["ARMATURE", "NODES", "NODES"]}
    for i, mesh in enumerate(base["meshes"]):
        obj = scene.collection.children[mesh["layer"]].all_objects[mesh["name"]]
        data = obj.data
        layer = mesh["layer"][:3]
        if layer in stacks:
            require([m.type for m in obj.modifiers] == stacks[layer] and len(data.shape_keys.key_blocks) == 21,
                    f"{layer} modifiers or shape keys changed")
        counts = [len(data.vertices), len(data.polygons), len(data.loop_triangles)]
        raw.append(counts)
        geom = obj.evaluated_get(graph).data
        evaluated = [len(geom.vertices), len(geom.polygons), len(geom.loop_triangles)]
        require(evaluated == [mesh[k] for k in ("vertices", "polygons", "triangles")],
                f"Blender viewport counts differ at mesh {i}")
        if counts != evaluated:
            rows.append([mesh["layer"][:3], *counts, *evaluated])
    for h in read_csv("research/hair.csv"):
        obj = scene.objects["Hair | " + h["region"]]
        for data, key in ((obj.data, "pool"), (obj.evaluated_get(graph).data, "active")):
            require(len(data.curves) == int(h[key]) and len(data.points) == int(h[key]) * int(h["points"]),
                    "Blender groom counts differ")
    require(digest(source) == base["source_sha256"], "Blender source changed during inspection")
    rows.append(["All 25", *map(sum, zip(*raw)),
                 *(sum(m[k] for m in base["meshes"]) for k in ("vertices", "polygons", "triangles"))])
    return table(["Layer", "Authored V", "Polygons", "Authored T", "Viewport V", "Polygons", "Viewport T"], rows)


def xyz(buf, offset, count):
    import numpy as np

    raw = np.frombuffer(buf, "<f4", 3 * count, offset).reshape(-1, 3)
    positions = raw[:, [0, 2, 1]].astype("<f8")
    positions[:, 2] *= -1
    return (positions / 1000).astype("<f4", order="C")


def check_edit(path, local, base, buf):
    """Compare all editable arrays before material packing, including unreferenced vertices."""
    import numpy as np

    pinned(path, "assembly/src/editable.rs")
    data = memoryview(path.read_bytes())
    start = 8 + 379_453  # HGPEDIT1 and the fixed-revision JSON inventory
    require(data[:8] == b"HGPEDIT1", "Wrong editable format")
    meshes, hair = json.loads(data[8:start].tobytes())
    cursor = start
    tissue = memoryview((local / "tissue/attributes.bin").read_bytes())
    samples = bytearray()
    offset = 0
    for i, (m, e) in enumerate(zip(base["meshes"], meshes, strict=True)):
        require(e == dict(m, offset=cursor - start), "Mismatched editable mesh inventory")
        n, t = m["vertices"], m["triangles"]
        end = offset + 3 * n * len(m["materials"])
        if i in EDIT_IDS:
            pos = m["offset"]
            finish = pos + 12 * n + 16 * t + 4 * m["polygons"]
            require(data[cursor:cursor + 12 * n] == xyz(buf, pos, n).tobytes(), "Editable vertex drift")
            require(data[cursor + 12 * n:cursor + finish - pos] == buf[pos + 12 * n:finish],
                    "Editable topology or material drift")
            cursor += finish - pos
            samples.extend(tissue[offset:end])
        offset = end
    for h, e in zip(base["hair"], hair, strict=True):
        require(e == dict(h, offset=cursor - start), "Mismatched editable hair inventory")
        pos = h["offset"]
        n = h["strands"] * h["points"]
        radii = np.frombuffer(buf, "<f4", n, pos + 12 * n) / np.float32(1000)
        size = 16 * n + 24 * h["strands"]
        require(data[cursor:cursor + 12 * n] == xyz(buf, pos, n).tobytes()
                and data[cursor + 12 * n:cursor + 16 * n] == radii.tobytes()
                and data[cursor + 16 * n:cursor + size] == buf[pos + 16 * n:pos + size],
                "Guide positions, radii or attachments changed")
        cursor += size
    skin = (local / "skin/attributes.bin").read_bytes()
    require(offset == len(tissue) and data[cursor:cursor + len(skin)] == skin
            and data[cursor + len(skin):] == samples, "Editable surface attributes changed")


def check_compositions(path, beard):
    states = json.loads((ROOT / "crates/assembly/src/states.json").read_bytes())
    expected = {f"{k}.bin": (e["bytes"], e["sha256"]) for k, e in states.items() if k.startswith("fat/")}
    expected["beard/guides.bin"] = (beard.stat().st_size, pinned(beard, "assembly/src/beard.rs"))
    with zipfile.ZipFile(path) as archive:
        require(archive.comment == b"HumanGenProc/1" and len(archive.infolist()) == len(expected) == 21
                and set(archive.namelist()) == expected.keys(), "Unexpected composition or beard inventory")
        for key, (size, sha) in expected.items():
            info = archive.getinfo(key)
            require(info.compress_type == zipfile.ZIP_STORED and info.file_size == size
                    and hashlib.sha256(archive.read(info)).hexdigest() == sha, "Raw composition or beard mismatch")


def source_draws(meshes, buffers):
    """Recover the original draw boundaries from used (vertex, slot) pairs."""
    import numpy as np

    draws = []
    missing = size = count = 0
    corners = hashlib.sha256()
    for mesh in meshes:
        buf = buffers[1] if "index" in mesh else buffers[0]
        n, t, pos = mesh["vertices"], mesh["triangles"], mesh["offset"]
        tri = np.frombuffer(buf, "<u4", 3 * t, pos + 12 * n)
        face = np.frombuffer(buf, "<u4", t, pos + 12 * n + 12 * t)
        mat = np.frombuffer(buf, "<u4", mesh["polygons"], pos + 12 * n + 16 * t)
        used = int(np.count_nonzero(np.bincount(tri)))
        missing += n - used
        if len(mesh["materials"]) > 1:
            pairs = tri.reshape(-1, 3) + n * mat[face, None]
            used = int(np.count_nonzero(np.bincount(pairs.ravel())))
        cost = 24 * used + 12 * t
        require(cost <= LIMIT, "Oversized source mesh requires intra-object splitting")
        transparent = mesh["layer"][:3] == "T12" or mesh["materials"] == ["Cornea | clear film"]
        if count and (size + cost > LIMIT or transparent):
            draws.append((count, False, corners.digest(), size))
            size, count, corners = 0, 0, hashlib.sha256()
        corners.update(xyz(buf, pos, n)[tri])
        count += t
        size += cost
        if transparent:
            draws.append((count, True, corners.digest(), size))
            size, count, corners = 0, 0, hashlib.sha256()
    if count:
        draws.append((count, False, corners.digest(), size))
    return draws, missing


def packed_pages(path, chunks):
    """Read packed vertices and local indices per page and check every file boundary."""
    import numpy as np

    for i, chunk in chunks:
        data = path.with_name(f"{path.stem}-{i:03}.bin").read_bytes()
        require(len(data) == chunk["bytes"] and hashlib.sha256(data).hexdigest() == chunk["sha256"],
                f"Static chunk {i} failed its length or digest check")
        offset = 0
        for page in chunk["pages"]:
            n, t = page["vertices"], page["triangles"]
            require(0 < n <= 65536 and t > 0, "Invalid page dimensions")
            coords = np.frombuffer(data, "<f4", n * 6, offset).reshape(-1, 6)[:, :3]
            offset += n * 24
            indices = np.frombuffer(data, "<u2", 3 * t, offset)
            offset += (6 * t + 3) & ~3
            require(indices.max() < n, "Page index out of bounds")
            box = np.array([coords.min(axis=0), coords.max(axis=0)])
            require(np.array_equal(box, np.array(page["bounds"], dtype="<f4")), "Inexact culling bounds")
            yield t, page["transparent"], coords[indices]
        require(offset == len(data), "Wrong page boundary")


def compare_draws(draws, pages):
    # Writer::push reverses page order within one draw. Corner order inside
    # each page is retained, including the winding of each triangle.
    for count, transparent, expected, _ in draws:
        blocks = []
        while count:
            page = next(pages, None)
            require(page is not None, "Missing page")
            triangles, blended, positions = page
            require(0 < triangles <= count and transparent == blended, "Draw boundary or blend mismatch")
            blocks.append(positions)
            count -= triangles
        h = hashlib.sha256()
        for block in reversed(blocks):
            h.update(block)
        require(h.digest() == expected, "Changed triangle corner positions or order")
    require(next(pages, None) is None, "Trailing page")


def head_view(pages):
    """Reproduce the native bake test's fixed, axis-aligned camera and conservative guard."""
    import numpy as np

    scale = np.float32(6) * np.float32(0.99)
    scales = np.array([scale / np.float32(480 / 800), scale])
    eye = np.array([0, 1.6], dtype="<f4")
    result = {}
    for name, mask in PRESETS.items():
        masked = [p for p in pages if mask & (1 << p["layer"])]
        retained = triangles = 0
        for p in masked:
            lo, hi = np.array(p["bounds"], dtype="<f4")[:, :2]
            distance = np.abs((hi + lo) * 0.5 - eye)
            extent = (hi - lo) * 0.5 + np.float32(0.0001)
            if np.all((distance - extent) * scales <= np.float32(1.001)):
                retained += 1
                triangles += p["triangles"]
        result[name] = [f"{retained} / {len(masked)}", triangles]
    return result


def audit_lod(folder, level, entries, buffers, hair):
    path = folder / f"{level}.json"
    pinned(path, "body-render/src/pages/bake.rs")
    info = json.loads(path.read_bytes())
    inv = info["inventory"]
    regions = len(hair)
    strands = sum(h["strands"] for h in hair)
    points = sum(h["strands"] * h["points"] for h in hair)
    if info["version"] in (2, 3):
        sets = info.get("editable", [])
        require(len(sets) == 21 and all(len(s) == 4 for s in sets), "Missing editable shading data")
    if info["version"] == 3:
        frames = info.get("frames", [])
        require(len(frames) == len(entries) and all(len(f) == 4 and f[3][0] in (0, 1, 2) for f in frames),
                "Wrong surface material frames")
    require(info["version"] in (1, 2, 3) and info["lod"] == level and inv["sampledSkin"]
            and inv["sampledTissues"] == (info["version"] != 3)
            and (regions, strands, points) == (inv["regions"], inv["strands"], inv["points"])
            and inv["upgraded"] == sum("index" in m for m in entries), "Wrong bake revision")
    layers = sorted({m["layer"] for m in entries})
    require(layers == [group["name"] for group in inv["layers"]], "Layer bits shifted")
    chunks = defaultdict(list)
    for i, chunk in enumerate(info["chunks"]):
        bits = {p["layer"] for p in chunk["pages"]}
        require(len(bits) == 1 and 0 <= min(bits) < len(layers), "Invalid layer chunk")
        chunks[bits.pop()].append((i, chunk))
    summary, live, static = [], 0, 0
    for bit, name in enumerate(layers):
        group = [m for m in entries if m["layer"] == name]
        n, t = topology(group)
        require(inv["layers"][bit] == dict(name=name, meshes=len(group), vertices=n, triangles=t),
                f"Source and baked inventory differ on bit {bit}")
        draws, missing = source_draws(group, buffers)
        files = chunks[bit]
        if name[:3] in EDIT_LAYERS:
            require(not files, "Editable mesh baked as static")
            live += sum(d[3] for d in draws)
            label = "edit"
        else:
            compare_draws(draws, packed_pages(path, files))
            static += sum(c["bytes"] for _, c in files)
            label = str(files[0][0]) if len(files) == 1 else f"{files[0][0]}–{files[-1][0]}"
        summary.append((label, missing))
    # Two closed shorts halves, 65 rings of 96 vertices plus two cap centres per half.
    garment = 2 * ((65 * 96 + 2) * 24 + (65 * 96 * 2) * 12)
    ribbons = 48 * points + 12 * (points - strands)
    require(static + live + garment + ribbons == inv["geometryBytes"], "GPU buffer budget differs")
    pages = [p for c in info["chunks"] for p in c["pages"]]
    files = len(info["chunks"])
    print(f"{level}: {files} files, {len(pages)} pages, "
          f"{static:,} static + {live:,} editable + {garment:,} garment + {ribbons:,} ribbon bytes")
    metrics = [f"{files} / {len(pages)}", sum(p["triangles"] for p in pages), static,
               live, ribbons, garment, inv["geometryBytes"]]
    return summary, metrics, head_view(pages)


def layer_table(meshes, full, viewport_files, full_files):
    layers = json.loads((ROOT / "tools/rig/baseline.json").read_bytes())["layers"]
    labels = {"rigid": "rigid", "weighted": "weighted", "indirect": "indirect", "via_helper": "helper"}
    rows = []
    for bit, name in enumerate(sorted(layers)):
        original = [m for m in meshes if m["layer"] == name]
        render = [m for m in full if m["layer"] == name]
        bindings = layers[name]
        require(len(original) == sum(bindings.values()), "Rig census differs from the assembly")
        route = " + ".join(f"{n} {labels[k]}" if len(bindings) > 1 else labels[k] for k, n in bindings.items())
        v, unused = viewport_files[bit]
        f, unused_full = full_files[bit]
        require(unused == unused_full, "Unreferenced vertex counts differ between levels")
        rows.append([str(bit), " ".join(name.split()), route, len(original), *topology(original),
                     sum("index" in m for m in render), *topology(render), unused, v, f])
    rows.append(["25", "Hair", "skin anchors", 0, "—", "—", "—", "—", "—", "—", "live", "live"])
    rows.append(["", "Anatomy total", "", len(meshes), *topology(meshes), sum("index" in m for m in full),
                 *topology(full), sum(n for _, n in full_files), "", ""])
    return table(["Bit", "Layer", "Binding", "Meshes", "View V", "View T", "Upgrades", "Full V", "Full T",
                  "Unused V", "View file", "Full file"], rows)


def detail_tables(meshes, full):
    states = json.loads((ROOT / "crates/assembly/src/states.json").read_bytes())
    editable = tuple(i for i, m in enumerate(meshes) if m["layer"][:3] in EDIT_LAYERS)
    require(editable == EDIT_IDS and all(tuple(states[f"fat/{p}"]["meshes"]) == editable for p in range(13, 33)),
            "Composition touches unexpected geometry")
    eyes = json.loads((ROOT / "tools/eyes/summary.json").read_bytes())["audit"]
    for where, audit in eyes.items():
        ids = states[f"eyes/{where}"]["meshes"]
        require({meshes[i]["name"] for i in ids} == set(audit["maximum_mm"]), "Gaze inventory changed")
    vertical = set(states["eyes/up"]["meshes"])
    common = set(states["eyes/left"]["meshes"])
    require(vertical == set(states["eyes/down"]["meshes"])
            and common == set(states["eyes/right"]["meshes"]) == set(states["eyes/converge"]["meshes"])
            and common < vertical, "Unexpected gaze dependencies")

    def counts(ids):
        return [*topology([meshes[i] for i in ids]), *topology([full[i] for i in ids])]

    pairs, groups = defaultdict(list), defaultdict(list)
    for i, m in enumerate(meshes):
        layer = m["layer"][:3]
        if i in vertical and layer not in {"T02", "T09"}:
            pairs[layer, m["name"][:-2]].append(i)
        if layer in {"T04", "T05", "T07", "T08", "T10"}:
            if i in vertical:
                label = "Globe parts" if layer == "T07" else "Eye muscles" if i in common else "Lid structures"
            else:
                labels = {s.split("|")[-1].split(".")[0].strip() for s in m["materials"]}
                label = " + ".join(sorted(labels))
            groups[layer, label].append(i)
    detail = []
    for (layer, label), ids in sorted(pairs.items()):
        require([meshes[i]["name"] for i in ids] == [label + ".l", label + ".r"], "Unpaired eye structure")
        detail.append([layer, label, "all" if ids[0] in common else "vertical", *counts(ids)])
    tissues = [[layer, label, len(ids), sum("index" in full[i] for i in ids), *counts(ids)]
               for (layer, label), ids in sorted(groups.items())]
    columns = ["View V", "View T", "Full V", "Full T"]
    return {"eyes": table(["Layer", "Both sides", "Gaze", *columns], detail),
            "tissues": table(["Layer", "Group", "Meshes", "Upgrades", *columns], tissues)}


def replace_table(text, name, content):
    start = f"<!-- begin {name} -->"
    end = f"<!-- end {name} -->"
    require(text.count(start) == text.count(end) == 1 and text.index(start) < text.index(end),
            f"Missing or duplicated table markers for {name}")
    return text[:text.index(start) + len(start)] + "\n\n" + content + "\n\n" + text[text.index(end):]


def audit(bake, source):
    import numpy as np

    local = ROOT / ".local"
    manifest = local / "assembly/manifest.json"
    replacements = local / "quality_mesh/render.json"
    sha = pinned(manifest, "assembly/src/lib.rs")
    pinned(replacements, "assembly/src/quality.rs")
    base = json.loads(manifest.read_bytes())
    render = json.loads(replacements.read_bytes())
    require(sha == render["base_manifest_sha256"] and base["source_sha256"] == render["source_sha256"],
            "Mismatched source and render supplement")
    buffers = []
    for data, filename in ((base, "assembly/data.bin"), (render, "quality_mesh/render.bin")):
        path = local / filename
        require(digest(path) == data["data_sha256"], "Source payload digest mismatch")
        buffers.append(memoryview(np.memmap(path, mode="r", dtype="u1")))
    meshes, hair = base["meshes"], base["hair"]
    full = upgraded(meshes, render["meshes"])
    tables = detail_tables(meshes, full)
    tables["groom"] = groom_table(hair)
    check_edit(bake / "edit.bin", local, base, buffers[0])
    check_compositions(bake.parent / "model.hgp", local / "beard/guides.bin")
    view_files, view_metrics, view_head = audit_lod(bake, "viewport", meshes, buffers, hair)
    full_files, full_metrics, full_head = audit_lod(bake, "full", full, buffers, hair)
    tables["layers"] = layer_table(meshes, full, view_files, full_files)
    tables["visibility"] = table(["Preset", "Mask", "View pages", "View T", "Full pages", "Full T"],
                                 [[name, f"0x{mask:07x}", *view_head[name], *full_head[name]]
                                  for name, mask in PRESETS.items()])
    labels = ["Static files / pages", "Indexed static triangles", "Static GPU bytes", "Editable surface GPU bytes",
              "Uncut ribbon GPU bytes", "Garment GPU bytes", "Total vertex and index bytes"]
    tables["buffers"] = table(["Rest geometry", "Viewport", "Full"],
                              zip(labels, view_metrics, full_metrics, strict=True))
    if source:
        tables["authored"] = source_table(source, base)
    return tables


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bake", type=Path, required=True, help="Bake directory from human-studio-bake --raw")
    parser.add_argument("--source", type=Path, help="Also check authored topology in Groom.blend with BlenderCLI")
    parser.add_argument("--write", action="store_true", help="Refresh only the audited tables")
    args = parser.parse_args()
    tables = audit(args.bake, args.source)
    doc = original = DOC.read_text(encoding="utf8")
    for name, result in tables.items():
        doc = replace_table(doc, name, result)
    if args.write:
        DOC.write_text(doc, encoding="utf8", newline="\n")
    else:
        require(doc == original, "Crosswalk differs from current measurements")
    print("Verified both bakes." + (" Checked Blender source." if args.source else " Blender source not opened."))


if __name__ == "__main__":
    main()
