"""Private full-rig census. Run with BlenderCLI, never save the source."""
import csv
import hashlib
import json
import math
import sys
from collections import Counter
from pathlib import Path

import bpy

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def rows(name):
    with (ROOT / "research/reference/PSN511-motion/checks" / name).open(encoding="utf8") as f:
        return list(csv.DictReader(f))


def weights(obj, rig):
    valid = {g.index: g.name for g in obj.vertex_groups
             if g.name in rig.data.bones and rig.data.bones[g.name].use_deform}
    influences = Counter()
    used = set()
    off_unit = 0
    for vertex in obj.data.vertices:
        total = 0.
        count = 0
        for group in vertex.groups:
            if group.group not in valid:
                continue
            if not math.isfinite(group.weight) or group.weight < 0:
                raise ValueError(obj.name)
            if group.weight:
                used.add(group.group)
                total += group.weight
                count += 1
        influences[count] += 1
        if count and abs(total - 1.) > 1e-4:
            off_unit += 1
    return dict(vertices=len(obj.data.vertices), unweighted=influences[0],
                off_unit=off_unit, histogram=dict(influences),
                used=sorted(valid[i] for i in used))


def binding(obj, rig):
    stack = [m for m in obj.modifiers if m.type == "ARMATURE"]
    record = dict(parent=obj.parent.name if obj.parent else None,
                  modifiers=[(m.name, m.type, m.show_viewport, m.show_render) for m in obj.modifiers])
    if stack:
        m = stack[0]
        if (len(stack) != 1 or obj.parent or m.object != rig or not m.use_vertex_groups
                or m.use_bone_envelopes or m.vertex_group or not m.show_viewport or not m.show_render):
            raise ValueError(f"Unsupported deform stack on {obj.name}")
        record.update(kind="weighted", preserve_volume=m.use_deform_preserve_volume,
                      weights=weights(obj, rig))
    elif obj.parent == rig and obj.parent_type == "BONE" and obj.parent_bone in rig.data.bones:
        record.update(kind="rigid", bone=obj.parent_bone)
    elif (obj.parent and obj.parent.type == "EMPTY" and obj.parent.parent == rig
          and obj.parent.parent_type == "BONE" and obj.parent.parent_bone in rig.data.bones):
        record.update(kind="via_helper", bone=obj.parent.parent_bone,
                      helper_drivers=[(d.data_path, d.array_index, d.driver.expression)
                                      for d in obj.parent.animation_data.drivers])
    else:
        refs = sorted({n.inputs["Object"].default_value.name for m in obj.modifiers
                       if m.type == "NODES" and m.show_viewport and m.show_render
                       for n in m.node_group.nodes if n.type == "OBJECT_INFO"
                       and n.inputs["Object"].default_value})
        record.update(kind="indirect" if refs else "unbound", references=refs)
    return record


def census(scene):
    rig, = (o for o in scene.objects if o.type == "ARMATURE")
    if rig.data.pose_position != "REST" or rig["Body fat percent"] != 12:
        raise ValueError("Wrong pose")
    bones = {}
    for b in rig.data.bones:
        bones[b.name] = dict(parent=b.parent.name if b.parent else "",
                             head=list(b.head_local), tail=list(b.tail_local),
                             deform=b.use_deform, matrix=[list(r) for r in b.matrix_local])
    drivers = []
    for fc in rig.animation_data.drivers:
        d = fc.driver
        inputs = [(v.name, t.id.name if t.id else None, t.data_path) for v in d.variables for t in v.targets]
        drivers.append(dict(path=fc.data_path, index=fc.array_index, type=d.type,
                            expression=d.expression, inputs=inputs))
    constraints = [dict(bone=b.name, type=c.type, target=c.target.name if c.target else None,
                        subtarget=c.subtarget, influence=c.influence, muted=c.mute)
                   for b in rig.pose.bones for c in b.constraints]
    controls = {}
    for item in rows("controls.csv"):
        pose = rig.pose.bones["Control  |  " + item["group"]]
        key = item["label"]
        meta = pose.id_properties_ui(key).as_dict()
        path = pose.path_from_id() + "[" + json.dumps(key) + "]"
        controls[item["id"]] = dict(
            path=path, value=pose[key],
            limits={k: meta[k] for k in ("min", "max", "default")},
            mismatch=[k for k in ("min", "max", "default") if abs(meta[k] - float(item[k])) > 1e-5],
            references=sum(t[1] == rig.name and t[2] == path for d in drivers for t in d["inputs"]))
    nodes = {}
    for item in rows("nodes.csv"):
        bone = bones[item["name"]]
        distances = {k: math.dist(bone[k], [float(item[f"{k}_{axis}_mm"]) for axis in "xyz"])
                     for k in ("head", "tail")}
        nodes[item["name"]] = dict(parent_matches=item["parent"] == bone["parent"], **distances)
    objects = {}
    for layer, expected in sorted(json.loads(scene["counts"]).items()):
        collection = scene.collection.children[layer]
        if len(collection.all_objects) != expected:
            raise ValueError(layer)
        for obj in collection.all_objects:
            objects[obj.name] = dict(layer=layer, **binding(obj, rig))
    for obj in objects.values():
        if obj["kind"] == "indirect":
            if any(objects[r]["kind"] not in ("weighted", "via_helper", "rigid") for r in obj["references"]):
                raise ValueError("Unresolved indirect binding")
    return dict(nodes=nodes, bones=bones, controls=controls, drivers=drivers,
                constraints=constraints, objects=objects)


def summary(data):
    objects = data["objects"]
    counts = Counter(o["kind"] for o in objects.values())
    weighted = [o["weights"] for o in objects.values() if o["kind"] == "weighted"]
    nodes = list(data["nodes"].values())
    controls = data["controls"]
    return dict(meshes=len(objects), bindings=dict(counts), bones=len(data["bones"]),
                deform_bones=sum(b["deform"] for b in data["bones"].values()),
                linked_rigid_bones=len({o["bone"] for o in objects.values() if o["kind"] == "rigid"}),
                archived_nodes=len(nodes), parent_differences=sum(not b["parent_matches"] for b in nodes),
                largest_head_delta_mm=max(n["head"] for n in nodes),
                largest_tail_delta_mm=max(n["tail"] for n in nodes),
                archived_controls=len(controls),
                limit_or_default_differences=sum(bool(c["mismatch"]) for c in controls.values()),
                no_driver_reference=sum(not c["references"] for c in controls.values()),
                drivers=len(data["drivers"]), pose_constraints=dict(Counter(c["type"] for c in data["constraints"])),
                base_vertices=sum(w["vertices"] for w in weighted),
                unweighted=sum(w["unweighted"] for w in weighted),
                affected_meshes=sum(bool(w["unweighted"]) for w in weighted),
                nonunit=sum(w["off_unit"] for w in weighted),
                layers={layer: dict(Counter(o["kind"] for o in objects.values() if o["layer"] == layer))
                        for layer in sorted({o["layer"] for o in objects.values()})})


def main(source, out):
    pin = json.loads((HERE.parent / "reference/baseline.json").read_bytes())["inputs"]["Groom.blend"]
    if digest(source) != pin:
        raise ValueError("Wrong source")
    out.mkdir(parents=True, exist_ok=False)
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    scene = bpy.context.scene
    scene.frame_set(240)
    data = census(scene)
    if digest(source) != pin:
        raise ValueError("Source changed")
    output = out / "rig.json"
    output.write_text(json.dumps(data, sort_keys=True, allow_nan=False), encoding="utf8")
    report = dict(source=pin, frame=scene.frame_current, census_sha256=digest(output), **summary(data))
    (out / "summary.json").write_text(json.dumps(report, sort_keys=True, allow_nan=False, indent=2) + "\n",
                                     encoding="utf8", newline="\n")
    print(report)


if __name__ == "__main__":
    main(*(Path(arg).resolve() for arg in sys.argv[1:]))
