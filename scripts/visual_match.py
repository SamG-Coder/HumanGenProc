"""Measure a candidate against an independently pinned browser bake.

Capture into new private directories to keep the paired evidence separate.
Use the original design_browser.py for the legacy pixel-exact regression.
"""
import json
from hashlib import sha256
from pathlib import Path

import numpy as np
from PIL import Image
from skimage.metrics import structural_similarity

from design_browser import capture
from studio_browser import browser_parser, run_browser, wait_for_frame

# None of the backdrop layers project into the requested close-ups.
CROPS = [
    ("head", "front", 4, [1, 3, 7, 14, 17, 19, 21, 22]),
    ("head", "side", 4, [1, 3, 14, 17, 19]),
    ("torso", "front", 7, [11, 12, 13, 14, 15, 16, 17, 18, 19, 20]),
    ("torso", "back", 7, [10, 14, 15, 17, 18, 19]),
    ("legs", "front", 7, [13, 14, 15, 17, 19]),
    ("eyes", "front", 4, [14, 17, 19, 21, 22]),
]
ORACLE = "eef09bc13ea4210d2cd2a5e4c7864b2cdbd46a3ff7adde5f49b22394c813b289"


# Registration changes the geometry by design. Only compare procedural
# substitutions on that build to its separately verified, same-fit reference.
FITTED = "41db0384122479a99a953c2189e9d5a519401cc2e3ae09c83da128e4cac20daf"


def more_views(page, save, layers):
    # Inspector grouping differs from renderer mask order.
    active = int(layers[-1].get_attribute("value")).bit_length() - 1
    layers = {int(item.get_attribute("value")).bit_length() - 1: item for item in layers}
    assert set(layers) == set(range(26))
    for focus, angle, empty, ids in CROPS:
        page.click("#reset")
        page.select_option("#focus", "head" if focus == "eyes" else focus)
        page.click("#" + angle)
        if focus == "eyes":
            for _ in range(10):
                page.click("#plus")
        for index in [empty, *ids]:
            if active != index:
                layers[index].check()
                layers[active].uncheck()
                active = index
            wait_for_frame(page)
            assert page.text_content("#visible") == "1 / 26 visible"
            assert int(page.locator("#layers label:has(small) input:checked").get_attribute("value")) == 1 << index
            suffix = "background" if index == empty else f"{index:02d}"
            save(f"{focus}-{angle}-{suffix}")
    page.click("#reset")


def record(page, url, directory, reference):
    manifests = []

    def observe(response):
        if response.url.endswith("/local/bake/full.json") and response.status == 200:
            manifests.append(sha256(response.body()).hexdigest())

    page.on("response", observe)
    capture(page, url, False, output=directory, inspect_layers=more_views)
    digests = set(manifests)
    if len(digests) != 1 or reference and digests != {reference}:
        raise ValueError(f"Expected one full-detail manifest, got {digests}")
    (directory / "full.sha256").write_text(digests.pop(), encoding="ascii")


def read(directory, name):
    with Image.open(directory / f"{name}.png") as image:
        return np.asarray(image.convert("RGB"), np.uint8)


def metrics(a, b, background):
    # Select the union of both subjects. A missing part must count as error.
    mask = np.any((a != background) | (b != background), axis=2)
    if not mask.any():
        raise ValueError("No visible subject in the comparison")
    error = np.abs(a.astype(np.int16) - b)
    peak = error.max(axis=2)
    if not peak.any():
        return dict(pixels=int(mask.sum()), changed=0, ssim=1., mae=0., p99=0, maximum=0,
                    worst_tile=0.)
    # Crop the work, keeping a margin for the 11x11 Gaussian kernel.
    y, x = np.nonzero(mask)
    crop = np.s_[max(y.min()-6, 0):y.max()+7, max(x.min()-6, 0):x.max()+7]
    def luminance(rgb):
        return rgb[crop].astype(np.float32) @ np.array([.2126, .7152, .0722], np.float32)
    _, score = structural_similarity(luminance(a), luminance(b), data_range=255, full=True,
                                     gaussian_weights=True, sigma=1.5, use_sample_covariance=False)
    # The worst local RGB deviation complements luminance SSIM. Sparse
    # one-pixel regions still contribute to peak error and the percentiles.
    def tiles(values):
        h, w = values.shape
        padded = np.pad(values, ((0, -h % 32), (0, -w % 32)))
        return padded.reshape(padded.shape[0]//32, 32, -1, 32).sum(axis=(1, 3))
    local = tiles(error.sum(axis=2)) / (3 * np.maximum(tiles(mask), 64))
    return dict(pixels=int(mask.sum()), changed=int(np.count_nonzero(peak)),
                ssim=float(score[mask[crop]].mean(dtype=np.float64)),
                mae=float(error[mask].mean()), p99=int(np.percentile(peak[mask], 99, method="higher")),
                maximum=int(peak.max()), worst_tile=float(local.max()))


def compare(reference, candidate, fitted=False):
    if fitted and (candidate / "full.sha256").read_text() != FITTED:
        raise ValueError("Expected the fitted Full candidate")
    if (reference / "full.sha256").read_text() != (FITTED if fitted else ORACLE):
        raise ValueError("Expected the Blender-corrected reference")
    values = json.loads((reference / "values.json").read_bytes())
    required = {f"layer-{i:02d}" for i in range(26)}
    required.update({"full", "head", "profile", "skeleton", "muscles", "organs", "skin", "restored",
                     "viewport", "beard", "chest-trim", "height", "fat-32", "fat-12"})
    for focus, angle, _, ids in CROPS:
        required.update(f"{focus}-{angle}-{i:02d}" for i in ids)
        required.add(f"{focus}-{angle}-background")
    if set(values) != required:
        raise ValueError("Incomplete reference comparisons")
    if values != json.loads((candidate / "values.json").read_bytes()):
        raise ValueError("Camera, design, visibility or inventory mismatch")
    # Isolated, disjoint layers reveal the backdrop and fixed garment in the
    # full-body views. Oblique and magnified views use their own empty frames.
    base = np.median([read(reference, f"layer-{i:02d}") for i in (1, 4, 8, 11, 24)],
                     axis=0).astype(np.uint8)
    results = {}
    for name in values:
        a, b = read(reference, name), read(candidate, name)
        if name.endswith("-background"):
            if not np.array_equal(a, b):
                raise ValueError(f"Backdrop differs in {name}")
            continue
        prefix = name.rsplit("-", 1)[0]
        if name in ("head", "beard", "profile"):
            prefix = "head-side" if name == "profile" else "head-front"
        key = prefix + "-background"
        background = read(reference, key) if key in values else base
        results[name] = metrics(a, b, background)
    (candidate / "similarity.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    for key in ["ssim", "mae", "p99", "maximum", "worst_tile"]:
        worst = sorted(results, key=lambda k: results[k][key], reverse=key != "ssim")[:5]
        print(key, [(name, round(results[name][key], 6)) for name in worst])
    print(len(results), "views,", sum(r["changed"] == 0 for r in results.values()), "identical")
    return results


def enforce(results):
    # Engineering tolerances for this renderer and fixed export resolution.
    # A good whole-body average cannot overrule a failed view or patch.
    failures = [key for key, r in results.items() if not (
        r["ssim"] >= .995 and r["mae"] <= .5 and r["p99"] <= 12
        and r["worst_tile"] <= 6 and r["maximum"] <= 40)]
    if failures:
        raise ValueError(f"Inspect local differences in {failures}")


if __name__ == "__main__":
    parser = browser_parser(__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--against", type=Path, help="Pinned v2 reference, or the fitted reference with --fitted")
    parser.add_argument("--fitted", action="store_true",
                        help="Capture or compare only the pinned head-registration pair")
    parser.add_argument("--compare-only", action="store_true")
    parser.add_argument("--enforce", action="store_true", help="Fail on a local or per-view regression")
    args = parser.parse_args()
    if args.enforce and args.against is None:
        parser.error("Supply --against to check a candidate")
    if not args.compare_only:
        args.output.mkdir(parents=True, exist_ok=False)
        reference = FITTED if args.fitted else ORACLE
        run_browser(args, record, args.output, reference if args.against is None else None)
    elif args.against is None:
        parser.error("Supply --against to compare existing captures")
    if args.against:
        results = compare(args.against, args.output, fitted=args.fitted)
        if args.enforce:
            enforce(results)
