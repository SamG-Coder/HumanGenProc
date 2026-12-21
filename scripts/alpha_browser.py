"""Exercise the static Studio from a clean browser at the GitHub project path.

Run against an isolated loopback server before publishing, then the live site.
The test uses the regular GPU configuration. Captures stay under .local.
"""
import argparse
from hashlib import sha256
import json
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import sync_playwright

from layer_crosswalk import PRESETS, ROOT, require
from studio_browser import change_fat, frame_difference, wait_for_design, wait_for_frame
from verify_pages import FILES, GLB_SHA, UNPUBLISHED
from rest_verify import PACK_SHA256

MASK = PRESETS["all"] & ~sum(1 << i for i in UNPUBLISHED)
PREFIX = "/HumanGenProc/"


def check_url(url):
    origin = urlsplit(url)
    require(origin.path == PREFIX and not origin.query and not origin.fragment
            and origin.hostname and not origin.username and not origin.password and (
                origin.hostname in ("127.0.0.1", "localhost") or
                url == "https://samg-coder.github.io/HumanGenProc/"), "Expected a project URL")
    return url


def lab(page, url, folder, exhaustive):
    errors, requests, failed = [], [], []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
    page.on("request", lambda r: requests.append(r.url.split("#")[0]))
    page.on("response", lambda r: failed.append((r.status, r.url)) if r.status >= 400 else None)
    page.set_default_timeout(90000)

    def settle():
        page.wait_for_selector("#layerPanel:not([aria-busy])", state="attached")
        wait_for_frame(page)
        status = page.text_content("#layerStatus")
        require(not status.strip(), status)
        require(page.is_visible("#studio"), page.text_content("#entryStatus"))

    def export(kind):
        wait_for_frame(page)
        page.click("#exportToggle")
        with page.expect_download() as download:
            page.click(f'button[data-format="{kind}"]')
        return download.value.path().read_bytes()

    def frame(name):
        raw = export("png")
        require(raw.startswith(b"\x89PNG") and len(raw) > 50000, "Blank viewport image")
        (folder / (name + ".png")).write_bytes(raw)
        return raw

    def capture(name):
        page.screenshot(path=folder / (name + ".png"))

    def edit(key, value):
        page.locator("#" + key).evaluate("""(el,x) => {
          el.value = x; el.dispatchEvent(new Event('input', {bubbles:true}));
        }""", value)

    def tab(key):
        page.click(f'label[for="view{key}"]')

    def layers(key):
        page.click("#" + key)
        settle()
        expected = PRESETS[key] & MASK
        require(page.get_attribute("#studio", "data-layer-mask") == str(expected) and
                page.get_attribute("#" + key, "aria-pressed") == "true" and
                page.inner_text("#visible") == f"{expected.bit_count()} / 23 visible", f"Bad layer set {key}")
        selected = page.locator("#layers label:has(small) input:checked").evaluate_all(
            "els => els.map(e => Number(e.value))")
        require(sum(selected) == expected, "Checkbox mask differs from drawn mask")

    def cold(fragment):
        page.goto(url + fragment)
        wait_for_design(page)
        settle()
        require(page.locator("#motionWalk, #motionPlay, #motionScrub, #jawCycle").count() == 0,
                "Private clip controls present")
        require(page.locator("#layers label:has(small)").count() == 23, "Unexpected layer count")

    def detail(name):
        page.select_option("#detail", name)
        wait_for_design(page)
        settle()
        require(json.loads(export("json"))["detail"] == name, "Detail switch failed")

    def preset(number):
        page.click(f"#preset{number-1}")
        page.wait_for_function("h => location.hash === h", arg=f"#english-1300s={number:02}")
        wait_for_design(page)
        wait_for_frame(page)

    try:
        cold("#seed=838865")
        timing = page.evaluate("""() => {
          const r = performance.getEntriesByType('resource');
          return {ms:Math.round(performance.now()),
                  transfer:r.reduce((sum,e)=>sum+e.encodedBodySize,0)
                      +performance.getEntriesByType('navigation')[0].encodedBodySize,
                  assets:r.filter(e=>e.name.includes('/assets/')).map(e=>[e.name.split('/').pop(), e.encodedBodySize])}
        }""")
        print("Cold seed 838865", json.dumps(timing), flush=True)
        expected = {"full.json", "exterior.bin", "exterior-14.bin", "eyes.bin", "full-037.bin", "detail.bin"}
        require({p for p, n in timing["assets"]} == expected, "Unexpected initial model download")
        require(page.get_attribute("#studio", "data-layer-mask") == str(PRESETS["skin"]), "Wrong exterior")
        page.evaluate("() => window.originalCanvas = document.querySelector('#viewport')")
        capture("studio")
        original = frame("seed")
        page.click("#randomSeed")
        wait_for_design(page)
        require(page.evaluate("() => window.originalCanvas === document.querySelector('#viewport')"),
                "Randomise replaced the canvas")
        page.select_option("#focus", "head")
        for i in range(1, 11):
            preset(i)
            if exhaustive:
                frame(f"preset-{i:02}")
        preset(5)
        require(page.evaluate("() => window.originalCanvas === document.querySelector('#viewport')"),
                "Presets replaced the canvas")
        require(len(original) > 0 and len(page.locator("#characters button").all()) == 10,
                "Missing character presets")
        page.click("#groomLibrary > summary")
        page.wait_for_selector("#groomLibrary:not([aria-busy])", state="attached")
        require(not page.text_content("#lookStatus").strip(), "Groom preview failed")
        require(page.locator("#lookScroll canvas[data-ready]").count() >= 32, "Missing style previews")
        capture("hair")
        page.click("#hairLooks0")
        page.click("#beardLooks5")
        require(page.is_checked("#beardEnable"), "Beard did not apply")
        page.click("#beardLooks1")
        page.click("#browLooks2")
        page.wait_for_selector("#groomLibrary:not([aria-busy])", state="attached")
        require(not page.is_checked("#beardEnable"), "Shave did not apply")
        page.click("#groomLibrary > summary")
        preset(5)
        tab("Motion")
        page.click("#jawFocus")
        before = frame("closed")
        edit("jawOpen", 18)
        page.wait_for_selector("#jawStatus", state="hidden")
        settle()
        opened = frame("open")
        require(frame_difference(before, opened)[1] > 50000, "Jaw did not open")
        capture("rig")
        edit("jawSide", 90)
        edit("jawForward", 80)
        require(frame_difference(opened, export("png"))[1] > 100, "No jaw excursions")
        page.click("#jawReset")
        require(frame_difference(before, export("png"))[0] <= 2, "Failed to reset jaw")
        edit("jawOpen", 18)
        settle()
        tab("Layers")
        layers("all")
        frame("open-all")
        require(page.get_attribute("#studio", "data-layer-mask") == str(MASK), "Wrong assembly")
        if exhaustive:
            for option in ("viewport", "full"):
                detail(option)
                frame(f"open-all-{option}")
            # A single inactive layer must be selectable, including Hair.
            for i in range(26):
                if MASK & (1 << i):
                    node = page.locator(f'#layers label:has(small) input[value="{1<<i}"]')
                    for new_mask in (MASK ^ (1 << i), MASK):
                        node.evaluate("el => el.click()")
                        settle()
                        require(page.get_attribute("#studio", "data-layer-mask") == str(new_mask),
                                f"Failed individual layer {i}")
        tab("Motion")
        page.click("#jawReset")
        page.click("#reset")
        tab("Layers")
        for name in ("muscles", "skeleton", "organs", "all"):
            layers(name)
            frame(name)
        tab("Simulation")
        for fat in (5, 12, 13, 22, 32) if not exhaustive else range(5, 33):
            change_fat(page, fat)
            settle()
        require(int(page.input_value("#fatValue")) == 32, "Composition change failed")
        tab("Layers")
        layers("skin")
        detail("viewport")
        for name in ("leftHand", "rightHand", "leftFoot", "rightFoot", "feet", "head"):
            page.select_option("#focus", name)
            frame(name)
        layers("all")
        frame("viewport-all")
        require(sha256(export("glb")).hexdigest() == GLB_SHA, "Unexpected GLB export")
        csv = export("csv").decode("utf8")
        require(len(csv.splitlines()) == 24 and not any(f'"T0{i}' in csv for i in (5, 7, 8)),
                "CSV includes withheld layers")
        tab("Motion")
        page.click(".rigExport details > summary")
        for ext, pin in (("glb", GLB_SHA), ("hgrz", PACK_SHA256)):
            with page.expect_download() as download:
                page.click(f'#motionPanel a[href$=".{ext}"]')
            require(sha256(download.value.path().read_bytes()).hexdigest() == pin, "Invalid rest download")
        if exhaustive:
            page.goto("about:blank")
            cold("#assembly")
            require(page.get_attribute("#studio", "data-layer-mask") == str(MASK), "Bad deep link")
            tab("Layers")
            layers("skin")
        outside = [r for r in requests if r != url and not (r.startswith(url) and r[len(url):] in FILES)]
        require(not outside, f"Unexpected network requests {outside[:4]}")
        require(not failed, f"HTTP errors {failed[:4]}")
        require(not errors, f"Browser errors {errors[:2]}")
        summary = dict(timing=timing, urls=sorted(set(requests)), errors=errors)
        (folder / "checks.json").write_text(json.dumps(summary, indent=2), encoding="utf8")
        print("Passed design, rig, downloads, composition, all presets, both detail levels and layer checks.",
              len(set(requests)), "distinct URLs", flush=True)
    except Exception:
        capture("error")
        print("Status", page.text_content("#entryStatus"), "errors", str(errors[:3])[:640], "HTTP", failed[:3])
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url", type=check_url)
    parser.add_argument("output", type=Path)
    parser.add_argument("--channel", default="msedge")
    parser.add_argument("--exhaustive", action="store_true")
    args = parser.parse_args()
    dest = args.output.resolve()
    require(dest.is_relative_to((ROOT / ".local").resolve()), "Use an ignored output folder")
    dest.mkdir(parents=True, exist_ok=False)
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel=args.channel)
        print(args.channel, browser.version, args.url, flush=True)
        try:
            lab(browser.new_page(viewport={"width": 1520, "height": 970}), args.url,
                dest, args.exhaustive)
        finally:
            browser.close()


if __name__ == "__main__":
    main()
