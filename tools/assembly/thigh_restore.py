"""Fit one conservative anterior correction to the pre-registration study.

Run with system Python. No pictures, template bodies, hand-placed points or
population targets enter the solve. Only private source arrays are read.
"""

import hashlib
import json
from pathlib import Path
import sys

import numpy as np

LOCAL = Path(__file__).resolve().parents[2] / ".local"
PINS = {
    "meta.json": "5ae06d8adabc480bd88ea742ff8911f6758b93dcead2e152eafc75f9b0cf0e35",
    "raw.npz": "b7b5f0096c450c20f77639f8fd751b61689092c86d491990be8d86ac26cee8dd",
    "fit.npz": "f0cd511cb4a13dddb5cd7b783666f713ecf83b3698d6017d0cbef7d02302a60c",
}
MUSCLES = (
    "Rectus femoris muscle",
    "Vastus medialis muscle",
    "Vastus lateralis muscle",
    "Vastus intermedius muscle",
)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def mesh(path, entry):
    with path.open("rb") as f:
        f.seek(entry["offset"])
        xyz = np.fromfile(f, "<f4", 3 * entry["vertices"]).reshape(-1, 3).astype(float)
        tri = np.fromfile(f, "<i4", 3 * entry["triangles"]).reshape(-1, 3)
    return xyz, tri


def volume(p, t):
    # Use the signed surface integral only on consistently oriented closed meshes.
    a, b, c = p[t].transpose(1, 0, 2)
    return np.einsum("ij,ij->", a, np.cross(b, c)) / 6000.0


def closed(t):
    i, j = t.ravel().astype(np.int64), np.roll(t, -1, axis=1).ravel().astype(np.int64)
    return np.array_equal(np.sort((i << 32) + j), np.sort((j << 32) + i))


def fade(x):
    u = np.clip(x, 0, 1)
    return u * u * (3 - 2 * u)


def basis(u):
    # Five non-negative Bernstein functions. Dropping the first and last
    # two fixes both value and first derivative at the measured boundaries.
    return np.stack(
        [k * u**i * (1 - u) ** (8 - i) for i, k in enumerate([28, 56, 70, 56, 28], 2)], axis=-1
    )


def correct(points, model):
    low, high, front, peak, start, stop = model["bounds"]
    x, y, z = points.T
    field = basis(np.clip((z - low) / (high - low), 0, 1)) @ model["weights"]
    moved = points.copy()
    moved[:, 1] -= (
        field * fade((-y - front) / (peak - front)) * fade((stop - np.abs(x)) / (stop - start))
    )
    return moved


def profile(femur, quad, fraction):
    z = femur[:, 2].min() + fraction * np.ptp(femur[:, 2])
    inside = lambda pts: pts[np.abs(pts[:, 2] - z) <= np.ptp(femur[:, 2]) / 40, 1]
    shaft = inside(femur)
    depth = -inside(quad).min()
    return depth + 0.5 * (shaft.max() + shaft.min()), depth


def solve(source, work):
    from scipy.optimize import nnls

    if not work.is_relative_to(LOCAL.resolve()):
        raise ValueError("Use a local work folder")
    for name, pin in PINS.items():
        if digest(source / name) != pin:
            raise ValueError("Unknown tissue source")
    meta = json.loads((source / "meta.json").read_bytes())
    data = np.load(source / "raw.npz")
    registered = np.load(source / "fit.npz")
    for folder, name, binary, pin in [
        (
            "assembly",
            "manifest.json",
            "data.bin",
            "2dd71cced6cf3a290a1811c14e5ecb59987b24a6699c2244ec39f8f57289c573",
        ),
        (
            "quality_mesh",
            "render.json",
            "render.bin",
            "6d0e0d009800787c6d808f80dd470d1eb17a773ffae17541c8e96198f36e7eb5",
        ),
    ]:
        index = LOCAL / folder / name
        if (
            digest(index) != pin
            or digest(LOCAL / folder / binary) != json.loads(index.read_bytes())["data_sha256"]
        ):
            raise ValueError("Unrecognised geometry")
    rows = json.loads((LOCAL / "assembly/manifest.json").read_bytes())["meshes"]
    full = {
        r["index"]: r for r in json.loads((LOCAL / "quality_mesh/render.json").read_bytes())["meshes"]
    }

    def get(name):
        i = next(i for i, r in enumerate(rows) if r["name"] == name)
        path = "quality_mesh/render.bin" if i in full else "assembly/data.bin"
        return mesh(LOCAL / path, full.get(i, rows[i]))

    def original(name):
        k = meta[name][1]
        return data["v" + k].astype(float), data["f" + k]

    sides = [("left", ".l"), ("right", ".r")]
    low = int(np.ceil(max(get("Patella - " + s)[0][:, 2].max() for s, _ in sides)))
    high = int(min(get("Hip bone - " + s)[0][:, 2].min() for s, _ in sides))
    femurs = [get("Femur - " + s)[0] for s, _ in sides]
    names = [m + suffix for _, suffix in sides for m in MUSCLES]
    quads = [get(n) for n in names]
    for n, (v, f) in zip(names, quads):
        if not closed(f) or not closed(original(n)[1]):
            raise ValueError(f"Open mesh {n}")

    def band(v):
        return v[(v[:, 2] > low) & (v[:, 2] < high)]

    front = int(np.ceil(-band(np.vstack(femurs))[:, 1].min()))
    peak = int(np.ceil(-band(np.vstack([p for p, _ in quads]))[:, 1].min()))
    # The spatial mask stays outside the quadriceps and inside the hand.
    start = int(np.ceil(abs(band(np.vstack([p for p, _ in quads]))[:, 0]).max()))
    stop = min(185, int(min(abs(get(r["name"])[0][:, 0]).min() for r in rows if r["layer"] == "Hand")))
    measured, terms = [], []
    for (_, suffix), femur in zip(sides, femurs):
        orig = original("Femur" + suffix)[0]
        before = np.vstack([original(n)[0] for n in names if n.endswith(suffix)])
        after = np.vstack([v for n, (v, f) in zip(names, quads) if n.endswith(suffix)])
        for z in np.linspace(low, high, 81):
            fraction = (z - femur[:, 2].min()) / np.ptp(femur[:, 2])
            src, _ = profile(orig, before, fraction)
            fit, edge = profile(femur, after, fraction)
            measured.append(max(0.0, src - fit))
            terms.append(fade((edge - front) / (peak - front)) * basis((z - low) / (high - low)))
    raw = np.array([volume(*original(n)) for n in names])
    fitted = np.array([volume(*item) for item in quads])
    first = np.array(
        [volume(registered["v" + meta[n][1]].astype(float), registered["f" + meta[n][1]]) for n in names]
    )
    weights = nnls(np.array(terms), measured)[0]
    model = dict(bounds=[low, high, front, peak, start, stop], weights=weights)

    def volumes():
        return np.array([volume(correct(v, model), f) for v, f in quads])

    # Displacement on just one axis makes each signed volume affine in
    # amplitude. Stop as soon as any muscle reaches its own source volume.
    gain = volumes() - fitted
    if not (np.all(gain > 0) and np.all(raw > fitted) and stop > start):
        raise ValueError("Unsupported registration")
    weights *= min(1.0, np.min((raw - fitted) / gain))
    model["weights"] = weights.round(6).tolist()
    model["peak_mm"] = float((basis(np.linspace(0, 1, 2049)) @ model["weights"]).max())
    restored = volumes()
    if not (np.all(restored > fitted) and np.all(restored < raw + 0.001)):
        raise ValueError("Volume overshoot")
    for r in rows:
        if r["layer"] in ("Thigh knee and leg", "Pelvic girdle", "Foot", "Hand"):
            v = get(r["name"])[0]
            if not np.array_equal(v, correct(v, model)):
                raise ValueError("Bone moved")
    model["cm3"] = {
        n: dict(source=a, registered=b, render=c, trial=d)
        for n, a, b, c, d in zip(names, raw, first, fitted, restored)
    }
    work.mkdir(parents=True, exist_ok=True)
    (work / "fit.json").write_text(json.dumps(model, indent=2, allow_nan=False), encoding="utf8")
    print(model["bounds"], model["weights"], model["peak_mm"])
    for i in [0, 4]:
        print(names[i], [round(float(v[i : i + 4].sum()), 3) for v in (raw, first, fitted, restored)])


if __name__ == "__main__":
    solve(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
