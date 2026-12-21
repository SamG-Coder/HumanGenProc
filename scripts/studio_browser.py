"""Private Edge smoke tests for the seeded full-detail studio."""
import argparse
import csv
import os
import subprocess
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from io import BytesIO
from urllib.parse import urlsplit

from layer_crosswalk import PRESETS
from PIL import Image, ImageChops
from playwright.sync_api import sync_playwright
from serve import ROOT


def local_url(value):
    parsed = urlsplit(value)
    if (parsed.scheme not in ("http", "https") or parsed.hostname not in ("localhost", "127.0.0.1", "::1")
            or parsed.username is not None or parsed.password is not None
            or parsed.path not in ("", "/") or parsed.query or parsed.fragment):
        raise argparse.ArgumentTypeError("Expected a loopback studio URL without query or fragment")
    return value.rstrip("/") + "/"


def browser_parser(description):
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("--url", type=local_url, help="Use an existing loopback server. Defaults to .local/studio")
    parser.add_argument("--channel", default="msedge")
    return parser


@contextmanager
def studio_url(url, studio=ROOT / ".local" / "studio"):
    if url:
        yield url
        return
    executable = "human-studio-server.exe" if os.name == "nt" else "human-studio-server"
    binary = studio / executable
    if not binary.is_file():
        raise FileNotFoundError(f"Build the standalone studio at {binary.parent} or pass --url")
    # The Rust server reports its OS-assigned port only after mounting the model.
    # Wait off-thread so startup failures also have a deadline on Windows pipes.
    with ThreadPoolExecutor(max_workers=1) as pool, subprocess.Popen(
        [str(binary), "--port", "0"], cwd=binary.parent, stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace",
        creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
    ) as child:
        try:
            address = pool.submit(child.stdout.readline).result(timeout=30).strip()
            if not address.startswith("http://127.0.0.1:"):
                raise RuntimeError(f"Rust studio failed to start. {address}")
            yield local_url(address)
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    child.kill()


def run_browser(args, test, *params):
    flags = ["--enable-features=WebMCPTesting", "--enable-blink-features=WebMCP,WebMCPTesting"]
    with studio_url(args.url) as url, sync_playwright() as pw:
        browser = pw.chromium.launch(channel=args.channel, headless=True,
                                     args=flags if getattr(args, "tools", False) else [])
        try:
            print(args.channel, browser.version, url, flush=True)
            page = browser.new_page(viewport={"width": 1536, "height": 980})
            return test(page, url, *params)
        finally:
            browser.close()


def verify_gate(page, paths):
    """Rust handles the form. No model bytes may cross the gate."""
    assert page.is_visible("#gate") and page.is_hidden("#studio")
    assert page.is_enabled("#age") and not page.is_checked("#age") and page.is_disabled("#continue")
    assert {path for path in paths if path.startswith("/pkg/")} == {
        "/pkg/human_host.js", "/pkg/human_host_bg.wasm",
    }
    assert not any(path.startswith("/local/") for path in paths), paths


def wait_for_design(page, key=None):
    """Wait for the committed body, including a rejected edit's rollback."""
    page.wait_for_function("""() => document.querySelector('#studio:not([hidden]):not([aria-busy])') !== null ||
        document.querySelector('#entryStatus').classList.contains('error')""")
    assert page.is_visible("#studio"), page.text_content("#entryStatus")
    state = page.get_attribute("#studio", "data-state")
    assert state is not None and page.get_attribute("#studio", "data-design") == state
    if key is not None:
        assert state == key, (state, key, page.text_content("#notice"))
    fat = page.input_value("#fatValue")
    assert state == ("" if int(fat) <= 12 else "fat/" + fat)
    return state


def wait_for_frame(page):
    # Camera and layer edits coalesce into a single draw on the next frame.
    page.evaluate("() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))")


def wait_for_preset(page, name):
    """Layer checkboxes can change before a deferred read commits to the canvas."""
    page.wait_for_selector("#layerPanel:not([aria-busy])", state="attached")
    wait_for_frame(page)
    status = page.text_content("#layerStatus")
    assert not status.strip(), status
    mask = PRESETS[name]
    assert page.get_attribute("#studio", "data-layer-mask") == str(mask), name
    assert page.get_attribute("#" + name, "aria-pressed") == "true", name
    assert page.text_content("#visible") == f"{mask.bit_count()} / 26 visible"
    selected = page.locator("#layers label:has(small) input:checked").evaluate_all(
        "els => els.map(e => Number(e.value))")
    assert sorted(selected) == [1 << i for i in range(26) if mask & (1 << i)], (name, selected)


def change_fat(page, level):
    page.fill("#fatValue", str(level))
    page.press("#fatValue", "Tab")
    wait_for_design(page, "" if level <= 12 else f"fat/{level}")


def frame_difference(before, after):
    a, b = (Image.open(BytesIO(image)).convert("RGBA") for image in (before, after))
    assert a.size == b.size
    delta = ImageChops.difference(a, b)
    maximum = max(pair[1] for pair in delta.getextrema())
    changed = sum(sum(band.histogram()[1:]) for band in delta.split())
    return maximum, changed


def verify_replay(before, after):
    # Multisample resolution can move a colour by one display code at an edge.
    # Enforce both a worst-channel bound and a strict changed-pixel budget.
    maximum, changed = frame_difference(before, after)
    print("Replay max channel delta", maximum, "changed channels", changed, flush=True)
    assert maximum <= 1 and changed <= 64


def verify_regions(page):
    """Measure the guide and point deltas for each individual body-hair bank."""
    with (ROOT / "research/hair.csv").open(encoding="utf-8", newline="") as stream:
        active = {r["region"]: (int(r["active"]), int(r["points"])) for r in csv.DictReader(stream)
                  if int(r["active"])}
    regions = page.locator("#hairRegion option").all_text_contents()
    assert len(regions) == len(active) == 19 and set(regions) == set(active)
    strands, points = 204_380, 1_433_542
    for name, (count, per_strand) in active.items():
        page.select_option("#hairRegion", name)
        page.fill("#hairValue", "0")
        page.press("#hairValue", "Enter")
        strands -= count
        points -= count * per_strand
        assert page.text_content("#strands") == f"{strands:,}", name
        assert page.text_content("#points") == f"{points:,}", name
    assert strands == points == 0
    page.check("#beardEnable")
    assert page.text_content("#strands") == "5,983"
    page.click('[data-reset="beard"]')
    assert page.text_content("#strands") == "0"
    page.select_option("#hairRegion", "Chest")
    page.click('[data-reset="hair"]')
    assert page.text_content("#strands") == "16,360"
    page.click("#groomReset")
    assert page.text_content("#strands") == "204,380"
    assert page.text_content("#points") == "1,433,542"
    print("All 19 active body regions agree with the source hair registry.", flush=True)


def exercise(page, url):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.set_default_timeout(60000)
    page.goto(url + "#seed=838865")
    page.check("#age")
    page.click("#continue")

    def ready():
        wait_for_design(page)
        assert page.inner_text("#resolution") == "457 / 457"
        assert page.inner_text("#vertices") == "12,471,853"
        assert page.inner_text("#triangles") == "24,886,457"
        assert not errors, errors

    def capture(name):
        page.mouse.move(1, 1)
        page.screenshot(path=ROOT / ".local" / f"studio-{name}.png")
        return page.locator("#viewport").screenshot()

    def edit(field, value):
        page.fill("#" + field, str(value))
        page.locator("#" + field).press("Tab")

    ready()
    wait_for_preset(page, "skin")
    assert page.input_value("#seed") == "838865"
    assert page.is_visible("#fatValue") and page.is_visible("#heightCm")
    assert not page.locator("#state, #muscleFrame, #animationMode").count()
    assert page.is_checked("#viewSimulation") and page.is_hidden("#motionPanel")
    page.click("label[for=viewMotion]")
    assert page.is_visible("#motionPanel") and page.is_hidden("#simulation")
    page.wait_for_selector('#motionPanel[data-state="playing"]')
    assert page.get_attribute("#motionPanel", "data-state") == "playing"
    page.click("label[for=viewSimulation]")
    assert page.get_attribute("#motionPanel", "data-state") == "rest"
    wait_for_preset(page, "skin")
    edit("seed", 334)
    page.click("#applySeed")
    ready()
    assert page.url.endswith("#seed=334")
    original = capture("seed334")
    page.click("#randomSeed")
    ready()
    assert page.input_value("#seed") != "334"
    edit("seed", 334)
    page.click("#applySeed")
    ready()
    verify_replay(original, capture("repeated"))
    page.click("#reference")
    ready()
    wait_for_preset(page, "skin")
    assert page.url.endswith("#reference") and page.input_value("#seed") == ""
    assert page.inner_text("#strands") == "204,380"
    page.click("#expandAll")
    verify_regions(page)
    page.select_option("#focus","head")
    clean = capture("clean")
    page.check("#beardEnable")
    assert page.inner_text("#strands") == "210,363", page.inner_text("#beardResult")
    assert capture("beard") != clean
    edit("beardValue", 0)
    assert page.inner_text("#strands") == "204,380"
    edit("beardDays", 3)
    assert page.inner_text("#strands") == "210,363"
    regrowth = capture("regrowth")
    assert regrowth != clean
    assert page.is_disabled("#beardPattern") and page.is_disabled("#beardGrain")
    page.select_option("#beardStyle", "1")
    edit("beardValue", 58)
    def variants(field, count):
        images = set()
        for i in range(count):
            page.select_option("#" + field, str(i))
            wait_for_frame(page)
            images.add(page.locator("#viewport").screenshot())
        assert len(images) == count, field
        page.select_option("#" + field, "0")
    variants("beardPattern", 5)
    variants("beardGrain", 4)
    page.select_option("#beardGrain", "3")
    change_fat(page, 32)
    assert page.input_value("#beardGrain") == "3"
    change_fat(page, 12)
    page.select_option("#beardStyle", "0")
    edit("beardValue", 0)
    verify_replay(regrowth, capture("stubble-restored"))
    page.click("#groomReset")
    verify_replay(clean, capture("restored"))
    edit("dietDays", 7)
    assert "14,840" in page.inner_text("#dietResult")
    edit("dietProtein", 130)
    edit("dietCarbs", 200)
    edit("dietFat", 60)
    assert "1,860" in page.inner_text("#dietResult") and "13,020" in page.inner_text("#dietResult")
    page.click('[data-reset="diet"]')
    assert "2,120" in page.inner_text("#dietResult")
    verify_replay(clean, capture("diet"))
    page.click("details.metrics:has(#compareHeight) > summary")
    page.click("#compareHeight")
    assert page.input_value("#heightCm") == "175.8"
    assert "+17.1 mm" in page.inner_text("#heightResult")
    edit("heightCm", 230)
    assert page.input_value("#heightCm") == "175.8"
    page.press("#heightRange", "ArrowUp")
    assert page.input_value("#heightCm") == "175.81"
    page.click('[data-reset="height"]')
    assert "+0.0 mm" in page.inner_text("#heightResult")
    page.click("#reset")
    change_fat(page, 32)
    ready()
    capture("fat32")
    page.click("label[for=viewLayers]")
    page.click("#muscles")
    wait_for_preset(page, "muscles")
    capture("muscles")
    page.click("label[for=viewSimulation]")
    change_fat(page, 22)
    ready()
    wait_for_preset(page, "muscles")
    capture("fat22")
    assert not errors, errors
    print("Seed, motion tabs, reference reset, trims, regrowth, nutrition, height, fat and muscles passed.")


if __name__ == "__main__":
    run_browser(browser_parser(__doc__).parse_args(), exercise)
