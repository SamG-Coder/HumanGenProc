"""Compare protected design frames with the pre-bake full-detail studio."""
import json
from urllib.parse import urlsplit

from PIL import Image
from serve import ROOT
from studio_browser import (
    browser_parser,
    frame_difference,
    run_browser,
    wait_for_design,
    wait_for_frame,
    wait_for_preset,
)

OUT = ROOT / ".local" / "design"
REFERENCE = OUT / "reference"


def capture(page, url, reference, *, output=None, inspect_layers=None):
    directory = output or (REFERENCE if reference else OUT / "current")
    directory.mkdir(parents=True, exist_ok=True)
    page.set_default_timeout(90000)
    errors, requests = [], []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda request: requests.append(urlsplit(request.url).path))
    page.goto(url + "#seed=838865")
    page.check("#age")
    page.click("#continue")
    page.wait_for_function("""() => !document.querySelector('#studio').hidden ||
        document.querySelector('#entryStatus').classList.contains('error')""")
    assert page.is_visible("#studio"), page.text_content("#entryStatus")
    # A baked build must never overwrite its own ground truth.
    if reference:
        assert "/local/data.bin" in requests and "/local/quality_mesh/render.bin" in requests
        assert not any(path.startswith("/local/bake/") for path in requests)
    else:
        assert "/local/bake/full.json" in requests
        wait_for_design(page, "fat/14")
        # Also support paired captures from the original, eager browser.
        if page.locator("#layerStatus").count():
            wait_for_preset(page, "skin")
            page.click("label[for=viewLayers]")
            page.click("#all")
            wait_for_preset(page, "all")
            page.click("label[for=viewSimulation]")
    assert page.text_content("#visible") == "26 / 26 visible"
    assert page.input_value("#seed") == "838865"
    assert page.input_value("#fatValue") == "14"
    assert page.input_value("#heightCm") == "175.8"
    assert page.text_content("#resolution") == "457 / 457"
    assert page.text_content("#triangles") == "24,886,457"
    assert page.text_content("#vertices") == "12,471,853"
    page.screenshot(path=directory / "studio.png")
    readings = {}

    def save(name):
        if not reference:
            wait_for_design(page)
        page.click("#exportMenu > button")
        with page.expect_download() as download:
            page.click('[data-format="png"]')
        path = directory / (name + ".png")
        download.value.save_as(path)
        with Image.open(path) as frame:
            assert frame.format == "PNG" and frame.size == (1100, 1200)
        readings[name] = page.evaluate("""() => ({
            values: Object.fromEntries(['seed','heightCm','fatValue','focus','detail','hairRegion',
                'hairValue','beardValue','beardDays'].map(id => [id, document.getElementById(id).value])),
            labels: Object.fromEntries(['visible','meshes','vertices','triangles','resolution',
                'regions','strands','points','zoom'].map(id => [id, document.getElementById(id).textContent])),
            layers: [...document.querySelectorAll('#layers label:has(small) input:checked')]
                .map(el => [el.value, el.parentNode.textContent]),
        })""")
        assert not errors, errors
        print(name, readings[name]["labels"]["visible"], flush=True)

    save("full")
    page.select_option("#focus", "head")
    save("head")
    page.click("#side")
    save("profile")
    page.click("#reset")
    page.click("label[for=viewLayers]")
    for preset in ("skeleton", "muscles", "organs", "skin"):
        page.click("#" + preset)
        if page.locator("#layerStatus").count():
            wait_for_preset(page, preset)
        save(preset)
    layers = page.locator("#layers label:has(small) input").all()
    assert len(layers) == 26
    for summary in page.locator("#layers details:not([open]) summary").all():
        summary.click()
    for index, selected in enumerate(layers):
        selected.check()
        if index:
            layers[index - 1].uncheck()
        else:
            for current in layers[1:]:
                if current.is_checked():
                    current.uncheck()
        wait_for_frame(page)
        assert page.text_content("#visible") == "1 / 26 visible"
        save(f"layer-{index:02d}")
    if inspect_layers is not None:
        inspect_layers(page, save, layers)
    page.click("#all")
    save("restored")
    page.click("label[for=viewSimulation]")

    def settle():
        page.wait_for_function("""() => !document.querySelector('#studio').hasAttribute('aria-busy')
            || document.querySelector('#entryStatus').classList.contains('error')""")
        assert page.is_visible("#studio"), page.text_content("#entryStatus")

    page.select_option("#detail", "viewport")
    settle()
    save("viewport")
    page.select_option("#detail", "full")
    settle()
    if not page.is_visible("#beardEnable"):
        page.click("#expandAll")
    page.check("#beardEnable")
    page.select_option("#focus", "head")
    save("beard")
    page.click("#reset")
    for field, value, name in (("hairValue", 0, "chest-trim"), ("heightCm", 182, "height"),
                               ("fatValue", 32, "fat-32"), ("fatValue", 12, "fat-12")):
        page.fill("#" + field, str(value))
        page.press("#" + field, "Tab")
        settle()
        save(name)
    (directory / "values.json").write_text(json.dumps(readings, indent=2), encoding="utf-8")
    return readings


def compare(readings):
    expected = json.loads((REFERENCE / "values.json").read_text(encoding="utf-8"))
    assert set(readings) == set(expected)
    results, mismatches = {}, []
    for name, values in readings.items():
        before = (REFERENCE / (name + ".png")).read_bytes()
        after = (OUT / "current" / (name + ".png")).read_bytes()
        maximum, changed = frame_difference(before, after)
        different = [field for field in values if values[field] != expected[name][field]]
        results[name] = dict(max_channel_delta=maximum, changed_channels=changed, differing_fields=different)
        if different or maximum > 1 or changed > 64:
            mismatches.append(name)
            print("Mismatch", name, results[name])
    (OUT / "comparison.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(len(results), "comparisons, max channel delta", max(r["max_channel_delta"] for r in results.values()),
          "total changed channels", sum(r["changed_channels"] for r in results.values()))
    assert not mismatches, mismatches


if __name__ == "__main__":
    parser = browser_parser(__doc__)
    parser.add_argument("--capture-reference", action="store_true",
                        help="Capture the pre-bake browser supplied via --url, before testing the Rust build")
    args = parser.parse_args()
    if args.capture_reference and not args.url:
        parser.error("Pass the original studio with --url to capture reference frames")
    if not args.capture_reference and not (REFERENCE / "values.json").is_file():
        parser.error("Capture reference frames from the original browser with --capture-reference --url first")
    readings = run_browser(args, capture, args.capture_reference)
    if not args.capture_reference:
        compare(readings)
