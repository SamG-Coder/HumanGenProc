"""Read-only screen-space comparison. No rescaling, registration or pixel edits."""
import hashlib
import json
from pathlib import Path
import sys

import numpy as np
from PIL import Image
from scipy.ndimage import binary_erosion

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/assembly"))
from check_pack import MANIFEST

W, H = 1100, 1200


def load_skin():
    path = ROOT / ".local/assembly"
    data = (path / "manifest.json").read_bytes()
    if hashlib.sha256(data).hexdigest() != MANIFEST:
        raise ValueError("Unexpected manifest")
    manifest = json.loads(data)
    mesh = next(m for m in manifest["meshes"] if m["name"] == "Skin   |   Outer surface")
    with (path / "data.bin").open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != manifest["data_sha256"]:
            raise ValueError("Unexpected data pack")
        stream.seek(mesh["offset"])
        xyz = np.fromfile(stream, "<f4", mesh["vertices"] * 3).reshape(-1, 3)
        faces = np.fromfile(stream, "<u4", mesh["triangles"] * 3).reshape(-1, 3)
    return xyz.astype(np.float64), faces


def silhouette(xy, faces):
    """Union triangle scan intervals at pixel centres. No occlusion assumption."""
    t = xy[faces]
    yy = t[:, :, 1]
    low, high = yy.min(axis=1), yy.max(axis=1)
    mask = np.zeros((H, W), dtype=bool)
    for row in range(H):
        y = row + 0.5
        a = t[(low <= y) & (high > y)]
        if not len(a):
            continue
        b = a[:, [1, 2, 0]]
        crosses = (a[:, :, 1] > y) != (b[:, :, 1] > y)
        x1, y1 = a[crosses].T
        x2, y2 = b[crosses].T
        x = (x1 + (x2 - x1) * (y - y1) / (y2 - y1)).reshape(-1, 2)
        ends = np.ceil(x - 0.5).astype(int).clip(0, W)
        events = np.bincount(ends.min(axis=1), minlength=W+1) - np.bincount(ends.max(axis=1), minlength=W+1)
        mask[row] = events.cumsum()[:-1] > 0
    return mask


def pixels(path):
    with Image.open(path) as img:
        if img.size != (W, H) or img.mode not in ("RGB", "RGBA"):
            raise ValueError(f"Unexpected canvas size or format in {path.name}")
        rgb = np.asarray(img)
        if rgb.shape[2] == 4 and np.any(rgb[:, :, 3] != 255):
            raise ValueError("Nonopaque canvas")
        return rgb[:, :, :3].astype(float)


def rgb_errors(a, b, region):
    if not np.any(region):
        raise ValueError("Empty comparison")
    delta = np.abs(a[region] - b[region])
    return dict(pixels=len(delta), mae=delta.mean(), rmse=np.sqrt(np.mean(delta ** 2)),
                p95=np.percentile(delta, 95), exact_fraction=np.all(delta == 0, axis=1).mean())


def edges(a, b, mask, excluded):
    """Compare visible horizontal boundaries against independent projected skin."""
    ys, xs = np.where(mask[:, 1:] != mask[:, :-1])
    good = (xs > 8) & (xs < W - 10) & ~excluded[ys]
    ys, xs = ys[good], xs[good]
    # Skip narrow gaps where the opposite contour could win the edge test.
    isolated = np.all(mask[ys[:, None], xs[:, None] + np.arange(-7, 1)] == mask[ys, xs, None], axis=1)
    isolated &= np.all(mask[ys[:, None], xs[:, None] + np.arange(1, 9)] == mask[ys, xs+1, None], axis=1)
    ys, xs = ys[isolated], xs[isolated]

    def offsets(image):
        line = image[ys[:, None], xs[:, None] + np.arange(-6, 8)]
        gradient = np.abs(np.diff(line, axis=1)).max(axis=2)
        return gradient.argmax(axis=1) - 6, gradient.max(axis=1) >= 10

    left, first = offsets(a)
    right, second = offsets(b)
    valid = first & second
    if not valid.any():
        raise ValueError("No visible silhouette edges")
    gap = np.abs(left[valid] - right[valid])
    return dict(samples=len(xs), matched=int(valid.sum()), cycles_visible=int(first.sum()),
                web_visible=int(second.sum()), cycles_within_1px=np.mean(np.abs(left[first]) <= 1),
                web_within_1px=np.mean(np.abs(right[second]) <= 1), paired_within_1px=np.mean(gap <= 1),
                mean_abs_px=gap.mean(), p95_px=np.percentile(gap, 95))


def compare(folder, label, xyz, faces):
    a, b = (pixels(folder / f"{source}-{label}.png") for source in ("cycles", "web"))
    centre, zoom = (1598, 7) if label == "head" else (865, 1)
    scale = 0.99 * zoom * H / 2000
    xy = np.column_stack((W / 2 + scale * xyz[:, 0], H / 2 + scale * (centre - xyz[:, 2])))
    mask = silhouette(xy, faces)
    x = (np.arange(W) + .5 - W / 2) / scale
    z = centre - (np.arange(H) + .5 - H / 2) / scale
    band = (z >= 515) & (z <= 1105)
    inner = binary_erosion(mask, iterations=3) & ~band[:, None]
    face = inner & (np.abs(x) < 58) & ((z >= 1510) & (z <= 1655))[:, None]
    result = dict(canvas=rgb_errors(a, b, np.ones_like(mask)), projected_interior=rgb_errors(a, b, inner),
                  central_face=rgb_errors(a, b, face), silhouette=edges(a, b, mask, band))
    if label == "body":
        core = (np.abs(x) < 210) & ((z >= 545) & (z <= 1080))[:, None]
        result["guard_core"] = rgb_errors(a, b, core)
        for source, image in zip(("cycles", "web"), (a, b)):
            r, g, blue = image[core].T
            if not ((blue > 190) & (r < 50) & (g < 150)).all():
                raise ValueError(f"Unexpected guard pixels in {source}")
    return result


if __name__ == "__main__":
    directory = Path(sys.argv[1])
    skin = load_skin()
    print(json.dumps({view: compare(directory, view, *skin) for view in ("head", "body")}, indent=2))
