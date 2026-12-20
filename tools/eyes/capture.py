import json, sys
from pathlib import Path
import bl_animation, bpy, numpy as np

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE.parent / "assembly"))
from export import values, digest, require, world, SKIN, fingerprint

LOCAL = ROOT / ".local"
PACK = LOCAL / "assembly"
OUT = LOCAL / "eyes"


def canonical(xyz):
    return (xyz[:, [0, 2, 1]].astype("f8") * [0.001, 0.001, -0.001]).astype(
        "<f4", order="C"
    )


def main(source):
    manifest = json.loads((PACK / "manifest.json").read_bytes())
    require(
        digest(PACK / "manifest.json")
        == "2dd71cced6cf3a290a1811c14e5ecb59987b24a6699c2244ec39f8f57289c573",
        "Wrong manifest",
    )
    require(
        digest(source) == manifest["source_sha256"]
        and digest(PACK / "data.bin") == manifest["data_sha256"],
        "Unexpected inputs",
    )
    OUT.mkdir(exist_ok=True)
    data = np.memmap(PACK / "data.bin", dtype="u1", mode="r")

    def base(offset, count, n=3, dtype="<f4"):
        return np.frombuffer(data, dtype, count * n, offset).reshape(count, n)

    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    print(bl_animation.subdivision_budget(), flush=True)
    scene = bpy.context.scene
    ctrl = scene.objects["Gaze | degrees and lids"]
    rig = next(o for o in scene.objects if o.type == "ARMATURE")
    keys = ["Look left", "Look up", "Converge"]
    print("CONTROLS", list(ctrl.keys()), ctrl.animation_data, flush=True)
    ranges = {
        k: [ctrl.id_properties_ui(k).as_dict()[v] for v in ("min", "max")] for k in keys
    }
    print(ranges, flush=True)
    topology = {}
    states = {}
    audit = {}
    for key, frame in [
        ("rest", 240),
        ("converge", 351),
        ("left", 256),
        ("right", 273),
        ("up", 291),
        ("down", 310),
    ]:
        scene.frame_set(frame)
        if rig["Body fat percent"] != 12:
            print(
                "Pinning rest body fat at",
                frame,
                "from",
                rig["Body fat percent"],
                "to 12",
                flush=True,
            )
            rig["Body fat percent"] = 12.0
            rig.update_tag()
            bpy.context.view_layer.update()
        require(
            rig.data.pose_position == "REST" and rig["Body fat percent"] == 12,
            "Moved rig",
        )
        graph = bpy.context.evaluated_depsgraph_get()

        def live(name):
            o = scene.objects[name]
            require(o.visible_get() and not o.hide_render and o.visible_camera, name)
            return o.evaluated_get(graph)

        control = [float(live(ctrl.name)[k]) for k in keys]
        angles = {
            k: np.degrees(live("Globe." + k).rotation_euler[:]).tolist() for k in "LR"
        }
        print(key, control, angles, flush=True)
        changed = []
        travel = {}
        hair_motion = {}
        max_error = 0.0
        retriangulated = []
        with (OUT / "pending.tmp").open("wb") as f:
            for i, row in enumerate(manifest["meshes"]):
                obj = live(row["name"])
                m = obj.data
                loops = values(m.loops, "vertex_index", dtype="<i4")
                starts = values(m.polygons, "loop_start", dtype="<i4")
                slots = values(m.polygons, "material_index", dtype="<i4")
                sig = fingerprint(loops, starts, slots)
                if key == "rest":
                    topology[i] = sig
                require(
                    sig == topology[i] and len(m.vertices) == row["vertices"],
                    row["name"],
                )
                xyz = world(
                    values(m.vertices, "co", 3), np.array(obj.matrix_world, dtype="<f4")
                )
                if row["name"] == SKIN:
                    skin = xyz
                original = base(row["offset"], row["vertices"])
                if np.array_equal(original, xyz):
                    continue
                require(key != "rest", "rest drift " + row["name"])
                m.calc_loop_triangles()
                tris = values(m.loop_triangles, "vertices", 3, "<i4")
                if not np.array_equal(
                    tris,
                    base(row["offset"] + 12 * len(xyz), row["triangles"], dtype="<i4"),
                ):
                    retriangulated.append(row["name"])
                travel[row["name"]] = float(
                    np.linalg.norm(xyz - original, axis=1).max()
                )
                changed.append(i)
                f.write(canonical(xyz))
            for r in manifest["hair"]:
                h = live("Hair | " + r["name"])
                n = r["strands"]
                pts = r["points"]
                require(
                    len(h.data.curves) == n and len(h.data.points) == n * pts, r["name"]
                )
                if not n:
                    continue
                xyz = world(
                    values(h.data.points, "position", 3),
                    np.array(h.matrix_world, dtype="<f4"),
                )
                original = base(r["offset"], len(xyz))
                off = r["offset"] + len(xyz) * 16
                a = np.column_stack(
                    [
                        values(
                            h.data.attributes["Anchor " + str(i)].data,
                            "value",
                            dtype="<i4",
                        )
                        for i in range(3)
                    ]
                )
                b = values(h.data.attributes["Barycentric"].data, "vector", 3)
                require(
                    np.array_equal(a, base(off, n, dtype="<i4"))
                    and np.array_equal(b, base(off + n * 12, n)),
                    r["name"],
                )
                max_error = max(
                    max_error,
                    float(
                        np.max(
                            np.linalg.norm(
                                np.einsum("ij,ijk->ik", b, skin[a]) - xyz[::pts], axis=1
                            )
                        )
                    ),
                )
                require(max_error < 0.001, r["name"])
                if not np.array_equal(original, xyz):
                    hair_motion[r["name"]] = float(
                        np.linalg.norm(xyz - original, axis=1).max()
                    )
                f.write(canonical(xyz))
        print(
            key,
            len(changed),
            "travel",
            travel,
            "hair",
            hair_motion,
            "retri",
            retriangulated,
            flush=True,
        )
        if key == "rest":
            require(not hair_motion, "rest hair drift")
            continue
        require(changed, key + " did not move")
        dest = OUT / (key + ".bin")
        (OUT / "pending.tmp").replace(dest)
        states[key] = dict(
            meshes=changed, sha256=digest(dest), bytes=dest.stat().st_size
        )
        audit[key] = dict(
            root_error_mm=max_error,
            frame=frame,
            control=control,
            angles=angles,
            maximum_mm=travel,
            hair_mm=hair_motion,
            retriangulated=retriangulated,
        )
    require(digest(source) == manifest["source_sha256"], "Source changed")
    (OUT / "index.json").write_text(json.dumps(dict(states=states)), encoding="utf8")
    (OUT / "audit.json").write_text(
        json.dumps(dict(keys=keys, ranges=ranges, audit=audit), indent=2),
        encoding="utf8",
    )


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
