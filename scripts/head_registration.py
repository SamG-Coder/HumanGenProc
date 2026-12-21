"""Inspect head registration on the installed WebGPU renderer and lock the original skull."""
import hashlib
import json
from pathlib import Path

from studio_browser import (
    browser_parser,
    change_fat,
    frame_difference,
    run_browser,
    wait_for_design,
    wait_for_frame,
    wait_for_preset,
)

ANGLES = {"side": ("side", None, 0), "front": ("front", None, 0), "back": ("back", None, 0),
          "reverse": ("front", "ArrowLeft", 16), "oblique": ("front", "ArrowRight", 7),
          "crown": ("front", "ArrowDown", 14)}
BASE = "746776dac8f2b1d19aeb7c2814b2db33e14af258252b819ced03475436e227c0"
STATES = ("skeleton", "cranium", "muscles", "neural", "brain", "all")
CRANIUM, NEURAL = 1, 17


def export(page, path):
    page.click("#exportMenu > button")
    with page.expect_download() as download:
        page.click('[data-format="png"]')
    download.value.save_as(path)


def check_nodes(page, directory, layers):
    """Occipital nodes must remain invisible through the back of the scalp."""
    page.click("#back")
    page.click("label[for=viewSimulation]")
    if not page.is_visible("#fatValue"):
        page.click("#expandAll")
    for level in range(12, 33):
        change_fat(page, level)
        page.click("label[for=viewLayers]")
        wait_for_frame(page)
        assert page.text_content("#visible") == "26 / 26 visible"
        full = directory / f"back-{level}.png"
        control = directory / f"back-{level}-without-lymph.png"
        export(page, full)
        layers[16].uncheck()
        wait_for_frame(page)
        assert page.text_content("#visible") == "25 / 26 visible"
        export(page, control)
        layers[16].check()
        wait_for_frame(page)
        peak, channels = frame_difference(full.read_bytes(), control.read_bytes())
        if peak > 1 or channels > 64:
            raise ValueError(f"Visible lymphatic surface at {level}% fat, peak {peak}, {channels} channels")
        page.click("label[for=viewSimulation]")
    print("No visible lymph nodes at all 21 body compositions.", flush=True)


def record(page, url, directory, check_all):
    page.set_default_timeout(90000)
    manifests, errors = [], []
    page.on("pageerror", lambda e: errors.append(str(e)))

    def observe(response):
        if response.url.endswith("/local/bake/full.json") and response.status == 200:
            manifests.append(hashlib.sha256(response.body()).hexdigest())

    page.on("response", observe)
    page.goto(url + "#seed=838865")
    page.check("#age")
    page.click("#continue")
    wait_for_design(page, "fat/14")
    assert page.text_content("#vertices") == "12,471,853"
    assert page.text_content("#triangles") == "24,886,457"
    assert page.text_content("#resolution") == "457 / 457"
    if page.locator("#faceSection").count():
        # Keep the original seed's body and grooming. A seeded portrait can
        # move the skull, and added scalp hair can conceal a registration error.
        page.click("#expandAll")
        for control in ("resetFace", "resetSkin", "cut0", "pigment0"):
            page.click("#" + control)
        assert page.text_content("#faceSummary") == "Original"
        assert page.text_content("#scalpStrands") == "0"
        assert page.input_value("#seed") == "838865" and page.input_value("#fatValue") == "14"
    page.select_option("#focus", "head")
    page.click("label[for=viewLayers]")
    # Load the same initial inventory as the pinned, eager reference.
    if page.locator("#layerStatus").count():
        wait_for_preset(page, "skin")
        page.click("#all")
        wait_for_preset(page, "all")
    assert page.text_content("#visible") == "26 / 26 visible"
    for summary in page.locator("#layers details:not([open]) summary").all():
        summary.click()
    layers = {int(item.get_attribute("value")).bit_length() - 1: item
              for item in page.locator("#layers label:has(small) input").all()}
    assert set(layers) == set(range(26))
    cameras = {}
    for state in STATES:
        if state in ("skeleton", "muscles", "all"):
            page.click("#" + state)
        elif state == "neural":
            page.click("#skeleton")
            layers[NEURAL].check()
        else:
            active = NEURAL if state == "brain" else CRANIUM
            layers[active].check()
            for key, item in layers.items():
                if key != active and item.is_checked():
                    item.uncheck()
        wait_for_frame(page)
        mask = sorted(key for key, item in layers.items() if item.is_checked())
        assert (CRANIUM in mask) == (state != "brain")
        assert (NEURAL in mask) == (state in ("brain", "neural", "all"))
        if state in ("cranium", "brain"):
            assert len(mask) == 1
        if state == "all":
            assert len(mask) == 26
        if state == "muscles":
            assert 14 in mask
        for angle, (initial, key, steps) in ANGLES.items():
            page.click("#" + initial)
            for _ in range(steps):
                page.press("#viewport", key)
            wait_for_frame(page)
            name = state + "-" + angle
            cameras[name] = [initial, key, steps, mask, page.text_content("#zoom")]
            export(page, directory / (name + ".png"))
            assert not errors, errors
        print(state, mask, flush=True)
    if check_all:
        check_nodes(page, directory, layers)
    assert not errors, errors
    assert len(set(manifests)) == 1
    (directory / "full.sha256").write_text(manifests[0], encoding="ascii")
    (directory / "cameras.json").write_text(json.dumps(cameras, indent=2), encoding="utf-8")


def compare(before, after):
    if (before / "full.sha256").read_text() != BASE:
        raise ValueError("Expected the authenticated unregistered Full assembly")
    cameras = json.loads((before / "cameras.json").read_bytes())
    if set(cameras) != {s + "-" + a for s in STATES for a in ANGLES}:
        raise ValueError("Incomplete paired captures")
    if cameras != json.loads((after / "cameras.json").read_bytes()):
        raise ValueError("Camera or mask mismatch")
    results = {}
    for name in cameras:
        peak, changed = frame_difference((before / (name + ".png")).read_bytes(),
                                         (after / (name + ".png")).read_bytes())
        results[name] = dict(peak=peak, changed_channels=changed)
    (after / "delta.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    failures = []
    for state in ("cranium", "skeleton"):
        changes = [name for name, item in results.items()
                   if name.startswith(state + "-") and item["changed_channels"]]
        print(f"{state} pixel-identical views {len(ANGLES) - len(changes)}/{len(ANGLES)}")
        failures.extend(changes)
    if failures:
        raise ValueError("Bone-only views changed in " + ", ".join(failures))
    for state in ("muscles", "brain", "all"):
        if not results[state + "-side"]["changed_channels"]:
            raise ValueError("Missing correction on " + state)
    print("All 12 bone-only views are pixel identical.")


if __name__ == "__main__":
    parser = browser_parser(__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--against", type=Path)
    parser.add_argument("--all-compositions", action="store_true")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    run_browser(args, record, args.output, args.all_compositions)
    if args.against:
        compare(args.against, args.output)
