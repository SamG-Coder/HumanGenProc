"""Build the private WebGPU walk table from the verified Blender extraction."""
from hashlib import sha256
import json
from pathlib import Path
import sys

import numpy as np

from walk_attachment import read_cloth, transfer
from walk_field import field

LOCAL = Path(__file__).resolve().parents[2] / ".local"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def connectivity(folder):
    """Directed triangle fans. Anchor only the elastic rims and closed caps."""
    data = (folder / "cloth.indices").read_bytes()
    require(data == (folder / "cloth32.indices").read_bytes() and
            sha256(data).hexdigest() == "2ac410256b288151a3c0448177a4d020edf23811003b6d1525ca054cb78c8d0d",
            "Original garment topology changed")
    faces = np.frombuffer(data, "<u4").reshape(-1, 3)
    # Each closed end has a shared centre. Its fan is not fabric.
    count = np.bincount(faces.ravel())
    caps = count > 10
    require(caps.sum() == 5 and len(count) == 12484, "Missing closure")
    closure = caps[faces].any(axis=1)
    pinned = np.unique(faces[closure])
    fabric = faces[~closure]
    directed = np.vstack([np.roll(fabric, n, axis=1) for n in range(3)])
    i, j, k = directed[np.argsort(directed[:, 0], kind="stable")].T
    offsets = np.r_[0, np.bincount(i, minlength=len(count)).cumsum()].astype("<u4")
    offsets += len(offsets)
    offsets[pinned] |= 1 << 31
    return np.r_[offsets, j | (k << 16)].astype("<u4")


def rigid_segments(names):
    """Index each bone by its triangle interval in the pinned bake.

    The writer emits batches in mesh order but reverses each batch's
    pages. Traversing those pages backwards replays batches last to first.
    """
    archive = json.loads((LOCAL / "assembly/manifest.json").read_bytes())
    meshes = archive["meshes"]
    layers = sorted(set(m["layer"] for m in meshes))
    palette = {n: i for i, n in enumerate(names)}
    output = []
    for layer, name in enumerate(layers):
        group = [m for m in meshes if m["layer"] == name]
        if not any(m["name"] in palette for m in group):
            continue
        require(all(m["name"] in palette for m in group), "Unexpected mixed bone layer")
        batches = [[]]
        size = 0
        for mesh in group:
            cost = 24 * mesh["vertices"] + 12 * mesh["triangles"]
            require(cost <= 32 * 1024**2, "Oversized single bone")
            if size + cost > 32 * 1024**2:
                batches.append([])
                size = 0
            batches[-1].append(mesh)
            size += cost
        end = 0
        for batch in reversed(batches):
            for mesh in batch:
                end += 3 * mesh["triangles"]
                output.append((layer, palette[mesh["name"]], end))
    require(sorted(row[1] for row in output) == list(range(180)), "Incomplete rigid binding")
    return np.asarray(output, dtype="<u4")


def pack(work):
    work = work.resolve()
    require(work.is_relative_to(LOCAL.resolve()), "Use a private walk directory")
    skin = np.load(work / "skin.npz")
    raw = np.load(work / "raw.npz")
    order = skin["order"]
    names = skin["names"]
    frames = np.load(work / "walk.npy")
    require(frames.shape == (74, 180, 2, 4) and np.isfinite(frames).all(), "Invalid clip")
    require(np.allclose(np.linalg.norm(frames[:, :, 0], axis=-1), 1, atol=1e-6)
            and frames[:, :, 0, 3].min() > 0, "Invalid rotation or sign change")
    require(len(names) == len(set(names)) == 180 and
            np.array_equal(np.sort(order), np.arange(134709)), "Changed draw order")
    arm_ids = np.load(work / "arm-ids.npy")
    arm_poses = np.load(work / "arm-poses.npy")
    arm_mix = np.load(work / "arm-mix.npy")
    require(arm_ids.shape == (60,) and np.unique(arm_ids).size == 60 and arm_ids.max() < len(names)
            and arm_poses.shape == (73, 60, 2, 4) and arm_mix.shape == (21,)
            and np.isfinite(arm_poses).all() and np.isfinite(arm_mix).all(), "Invalid arm motion")
    body = np.load(work / "bound.npy")
    faces, weights = raw["triangles"], raw["weights"]
    patch = np.load(work / "thigh.npz")
    ix = patch["ids"][:, None], patch["groups"]
    require(np.array_equal(weights[ix], patch["original"]), "Unrecognised tissue patch")
    weights[ix] = patch["corrected"]
    other = np.delete(np.arange(len(names)), patch["groups"])
    require(np.array_equal(body[:, other], skin["weights"][:, other]), "Unrelated channels changed")
    require(all((work / "corrected" / f"{i:03d}.bin").stat().st_size == len(body) * 12
                for i in range(len(frames) - 1)), "Incomplete Blender check")
    clothes = LOCAL / "walk-attachment"
    bind, gap = transfer(raw["xyz"], faces, weights, read_cloth(clothes / "cloth.bin"))
    end, gap32 = transfer(np.load(work / "raw32.npy"), faces, weights, read_cloth(clothes / "cloth32.bin", 32))
    require(body.shape == (134709, 180) and bind.shape == end.shape == (12484, 180),
            "Unexpected binding inventory")
    table = np.vstack([body, bind, end])
    require(not table[:8].any() and np.allclose(table[8:].sum(1), 1, atol=1e-5)
            and np.isfinite(table).all() and table.min() >= 0, "Invalid group membership")
    row, bone = np.nonzero(table)
    starts = np.r_[0, np.bincount(row, minlength=len(table)).cumsum()]
    grid = field(LOCAL, names, work)
    require(grid.dtype == np.uint8 and grid.shape == (57,187,81) and grid.max() < len(names),
            "Invalid internal motion field")

    # Absolute offsets in u32 words. Preserve every nonzero influence as a
    # full f32, with one byte per group id. No bind positions are shipped.
    header = np.zeros(16, dtype="<u4")
    header[:4] = [int.from_bytes(b"HGW1", "little"), len(body), len(bind), len(frames)-1]
    header[9] = list(names).index("Cranium")
    output = bytearray(header.nbytes)
    for slot, part in enumerate([order.astype("<u4"), starts.astype("<u4"), bone.astype("u1"),
                                 table[row, bone].astype("<f4"), grid], 4):
        header[slot] = len(output) // 4
        output.extend(part.tobytes())
        output.extend(bytes(-len(output) % 4))
    header[10] = len(output) // 4
    output.extend(connectivity(clothes).tobytes())
    header[11] = len(output) // 4
    output.extend(np.column_stack([gap, gap32]).astype("<f2").tobytes())
    output[:header.nbytes] = header.tobytes()
    output.extend(rigid_segments(names).tobytes())
    output.extend(arm_ids.astype("<u4").tobytes())
    output.extend(arm_mix.astype("<f4").tobytes())
    output.extend(arm_poses.astype("<f4").tobytes())
    output.extend(frames[:-1].astype("<f4").tobytes())
    dest = work / "walk.bin"
    dest.write_bytes(output)
    print(len(row), "group memberships,", len(output), "bytes", sha256(output).hexdigest())


if __name__ == "__main__":
    pack(Path(sys.argv[1]) if len(sys.argv) == 2 else LOCAL / "skeleton-original")
