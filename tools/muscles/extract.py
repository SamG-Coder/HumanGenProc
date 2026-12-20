"""Capture private T04 rest anchors, pose palettes and evaluated reference vertices."""

import json
import sys
from pathlib import Path

import bpy
import numpy as np

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools/reference'))
from freeze import digest, fingerprint, values


def topology(mesh):
    return fingerprint(values(mesh.loops, "vertex_index", dtype="<i4"),
                       values(mesh.polygons, "loop_start", dtype="<i4"))

FRAMES = (1, 18, 35)


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def world(obj):
    xyz = values(obj.data.vertices, "co", 3)
    mat = np.array(obj.matrix_world, dtype="<f4")
    return xyz @ mat[:3, :3].T + mat[:3, 3]


def extract(source, mapping, out):
    pin = json.loads((ROOT / "tools/reference/baseline.json").read_bytes())
    require(digest(source) == pin["inputs"]["Groom.blend"], "Wrong scene")
    require(digest(mapping) == pin["mapping_sha256"], "Wrong mapping")
    frozen = json.loads(mapping.read_bytes())["objects"]
    out.mkdir(parents=True, exist_ok=False)
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    scene = bpy.context.scene
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    scene.frame_set(240)
    require(rig.data.pose_position == "REST" and rig["Body fat percent"] == 12, "Wrong rest pose")
    dg = bpy.context.evaluated_depsgraph_get()
    bones = [b.name for b in rig.data.bones if b.use_deform]
    bone_ids = {name: i for i, name in enumerate(bones)}
    rows = []
    selected = []
    with (out / 'bind.bin').open('wb') as stream:
        for name, record in frozen.items():
            if not record["inventory"][0].startswith("T04"):
                continue
            obj = scene.objects[name]
            ev = obj.evaluated_get(dg)
            mesh = ev.data
            actual = fingerprint(values(mesh.vertices, 'co', 3), np.array(ev.matrix_world, dtype='<f4'),
                                 values(mesh.loops, 'vertex_index', dtype='<i4'),
                                 values(mesh.polygons, 'loop_start', dtype='<i4'),
                                 values(mesh.polygons, 'material_index', dtype='<i4'))
            require(record['geometry_sha256'] == actual, name)
            mods = [m for m in obj.modifiers if m.show_viewport]
            arm = mods[-1]
            require(arm.type == 'ARMATURE' and arm.object == rig and arm.use_deform_preserve_volume
                    and not arm.vertex_group and not arm.use_bone_envelopes, name)
            require(len(mesh.vertices) == len(obj.data.vertices), name)
            lookup = {g.index: bone_ids[g.name] for g in obj.vertex_groups if g.name in bone_ids}
            weights = [(i, lookup[g.group], g.weight) for i, v in enumerate(mesh.vertices)
                       for g in v.groups if g.group in lookup and g.weight > 0]
            packed = np.array(weights, dtype=[('vertex', '<u4'), ('bone', '<u4'), ('weight', '<f4')])
            totals = np.bincount(packed['vertex'], packed['weight'], minlength=len(mesh.vertices))
            require(np.max(abs(totals-1)) < 1e-5, f"{name}: non-unit weight")
            row = dict(name=name, vertices=len(mesh.vertices), influences=len(weights),
                       bones=sorted(set(int(i) for i in packed['bone'])), offset=stream.tell(),
                       modifiers=record["modifiers"], nodes=[m.node_group.name for m in mods if m.type == 'NODES'],
                       shape_keys=bool(obj.data.shape_keys), topology=topology(mesh))
            world(ev).tofile(stream)
            packed.tofile(stream)
            rows.append(row)
            selected.append(obj)
    require(len(rows) == 615, 'Missing T04 meshes')
    meta = dict(meshes=rows, bones=bones, frames=list(FRAMES), scale_deviation={}, inputs=pin['inputs'])
    print('weights', sum(r['influences'] for r in rows), flush=True)
    rig.data.pose_position = 'POSE'
    for frame in FRAMES:
        scene.frame_set(frame)
        dg = bpy.context.evaluated_depsgraph_get()
        a = rig.evaluated_get(dg)
        palette = []
        scale = 0.
        for name in bones:
            transform = a.matrix_world @ a.pose.bones[name].matrix @ a.data.bones[name].matrix_local.inverted() @ a.matrix_world.inverted()
            scale = max(scale, *(abs(s - 1) for s in transform.to_scale()))
            palette.append([*transform.to_quaternion(), *transform.translation])
        require(scale < 1e-5, 'Nonrigid pose palette')
        meta['scale_deviation'][frame] = scale
        with (out / f'{frame}.bin').open('wb') as stream:
            np.array(palette, dtype='<f4').tofile(stream)
            for row, obj in zip(rows, selected):
                ev = obj.evaluated_get(dg)
                require(len(ev.data.vertices) == row['vertices'], obj.name)
                require(topology(ev.data) == row['topology'], obj.name)
                world(ev).tofile(stream)
    require(digest(source) == pin["inputs"]["Groom.blend"], 'Changed scene')
    meta['files'] = {p.name: digest(p) for p in out.glob('*.bin')}
    (out / 'index.json').write_text(json.dumps(meta, indent=2), encoding='utf8')


if __name__ == '__main__':
    extract(*(Path(a).resolve() for a in sys.argv[1:]))
