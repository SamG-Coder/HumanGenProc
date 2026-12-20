"""Local full-detail Edge regression for switching body composition and orbiting the head."""
import argparse
import json
import math
import threading
from io import BytesIO
from urllib.parse import urlsplit

from PIL import Image, ImageChops
from playwright.sync_api import sync_playwright

from serve import ROOT, server
from studio_browser import verify_replay

OUT = ROOT / ".local" / "switch"


def snapshot(page):
    page.click("#exportMenu > button")
    with page.expect_download() as result:
        page.click('[data-format="json"]')
    return json.loads(result.value.path().read_text(encoding="utf8"))


def verify_seed_cycle(page):
    def apply(seed):
        page.fill("#seed", str(seed))
        page.click("#applySeed")
        page.wait_for_function("""seed =>
            document.querySelector('#studio:not([hidden]):not([aria-busy])') !== null &&
            location.hash === '#seed=' + seed
        """, arg=seed)
        recipe = snapshot(page)
        assert recipe["seed"] == seed
        page.mouse.move(1, 1)
        return recipe, page.locator("#viewport").screenshot()

    first, first_frame = apply(334)
    other, other_frame = apply(511)
    last, last_frame = apply(334)
    assert first == last, "Seed replay did not restore the complete character and controls"
    assert other["controls"] != first["controls"] and other_frame != first_frame
    verify_replay(first_frame, last_frame)


def exercise(page, url):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.set_default_timeout(60000)
    page.goto(url + "#preset=17")
    # Install before WASM starts so even a cached requestDevice method is
    # observable. Verify the counter against the initial allocation.
    page.evaluate("""() => {
        window.switchAudit = {devices: 0};
        const original = GPUAdapter.prototype.requestDevice;
        GPUAdapter.prototype.requestDevice = function(...args) {
            window.switchAudit.devices++;
            return original.apply(this, args);
        };
    }""")
    page.check("#age")
    page.click("#continue")
    page.wait_for_selector("#studio")
    page.select_option("#focus", "head")
    page.click("#side")
    page.click("#expandAll")
    page.evaluate("""() => {
        const audit = window.switchAudit;
        if (audit.devices !== 1) throw Error('Expected one initial device, got ' + audit.devices);
        Object.assign(audit, {
            canvas: document.querySelector('#viewport'), hiddenChanges: 0, changes: [], devices: 0
        });
        document.querySelector('#randomSeed').addEventListener('click', () => {
            audit.button = document.querySelector('#exportMenu > button');
            audit.start = performance.now();
        }, true);
        const observer = new MutationObserver(records => {
            for (const record of records) {
                const expectedHidden = record.target.id === 'gate';
                if ((record.oldValue !== null) !== expectedHidden || record.target.hidden !== expectedHidden)
                    audit.hiddenChanges++;
            }
        });
        for (const element of document.querySelectorAll('#studio, #gate')) {
            observer.observe(element, {attributeFilter:['hidden'], attributeOldValue:true});
        }
        document.addEventListener('change', event => {
            if (event.target.id === 'fatPercent') audit.changes.push(performance.now());
        }, true);
    }""")

    def verify(level, count):
        page.wait_for_function("""level =>
            document.querySelector('#state').value === 'fat/' + level &&
            document.querySelector('#studio:not([hidden]):not([aria-busy])') !== null
        """, arg=level)
        result = page.evaluate("""() => new Promise(resolve => requestAnimationFrame(() =>
            requestAnimationFrame(() => {
                const {canvas, changes, hiddenChanges} = window.switchAudit;
                resolve({sameCanvas:canvas === document.querySelector('#viewport'), hiddenChanges,
                         count:changes.length, ms:performance.now() - changes.at(-1)});
            })))""")
        print(f"Composition {level}, change to two frames after selection", result, flush=True)
        assert result["count"] == count and result["sameCanvas"]
        assert result["hiddenChanges"] == 0, "Studio or age gate visibility changed"
        assert page.input_value("#focus") == "head"
        assert page.get_attribute("#side", "aria-pressed") == "true"
        assert page.text_content("#resolution") == "457 / 457"
        assert page.text_content("#vertices") == "12,471,853"
        assert page.text_content("#triangles") == "24,886,457"
        assert not errors, errors

    for count, level in enumerate((31, 17), 1):
        page.fill("#fatValue", str(level))
        page.press("#fatValue", "Tab")
        verify(level, count)

    page.check("#beardEnable")
    assert page.text_content("#strands") == "210,363"
    # Dispatch in one event loop turn to exercise cancellation without Playwright
    # serialising each change behind a large synchronous GPU upload.
    page.evaluate("""() => {
        for (const level of [19, 23, 28]) {
            const field = document.querySelector('#fatPercent');
            field.value = level;
            field.dispatchEvent(new Event('input'));
            field.dispatchEvent(new Event('change'));
        }
    }""")
    verify(28, 5)
    page.screenshot(path=OUT / "side.png")
    current = snapshot(page)
    assert current["state"] == "fat/28"
    assert math.isclose(current["view"]["yaw"], math.pi / 2)
    assert current["view"]["focus"] == "head" and current["view"]["zoom"] == 6
    box = page.locator("#viewport").bounding_box()
    x, y = (round(box[k] + box[s] / 2) for k, s in (("x", "width"), ("y", "height")))

    def crop_head(left=0, top=0):
        frame = Image.open(BytesIO(page.locator("#viewport").screenshot())).convert("RGB")
        return frame.crop((frame.width // 2 + left - 170, frame.height // 2 + top - 170,
                           frame.width // 2 + left + 170, frame.height // 2 + top + 170))

    before = crop_head()
    page.keyboard.down("Shift")
    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(x + 60, y + 40)
    page.mouse.up()
    page.keyboard.up("Shift")
    shifted = crop_head(60, 40)

    def error(image):
        return sum(index % 256 * n for index, n in enumerate(ImageChops.difference(before, image).histogram()))

    assert error(shifted) < .25 * error(crop_head()), "The head did not follow the pan"
    pan = snapshot(page)["view"]
    assert pan["panX"] > 0 and pan["panY"] > 0
    assert pan["yaw"] == current["view"]["yaw"] and pan["pitch"] == 0
    print("Shift-drag moved the head right 60 and down 40 pixels", flush=True)
    for dx in (50, -50):
        page.click("#front")
        page.mouse.move(x, y)
        page.mouse.down()
        page.mouse.move(x + dx, y)
        page.mouse.up()
        page.wait_for_selector('#front[aria-pressed="false"]')
        current = snapshot(page)
        assert current["state"] == "fat/28"
        view = current["view"]
        print(f"Horizontal drag {dx}px, yaw {view['yaw']}", flush=True)
        assert math.isclose(view["yaw"], -dx * .008, abs_tol=1e-6) and view["pitch"] == 0
    page.click("#reset")
    for angle in ("side", "back", "front"):
        page.click("#" + angle)
        with page.expect_download() as result:
            page.click("#exportMenu > button")
            page.click('[data-format="png"]')
        result.value.save_as(OUT / f"hands-{angle}.png")
    # Pinned full-detail 28% side frame. The foreground fingers must retain
    # distinct edges even directly in front of the shorts.
    with Image.open(OUT / "hands-side.png") as frame:
        assert frame.size == (1100, 1200)
        luma = frame.convert("L")
        # Background beside the leg openings must stay clear of the original
        # rectangular tissue guard, including its narrow top and bottom faces.
        for box in ((452, 732, 475, 760), (627, 732, 659, 760)):
            assert luma.crop(box).getextrema()[0] > 180, ("Stray geometry by the cuff", box)
        fingers = luma.crop((510, 650, 555, 720))
        adjacent = luma.crop((511, 650, 556, 720))
        edges = ImageChops.difference(fingers, adjacent).histogram()
        assert sum(edges[15:]) >= 50, "Foreground fingers hidden by the shorts"
    assert page.is_checked("#beardEnable") and page.text_content("#strands") == "210,363"
    for source in ("fat/28", "seed", "eyes/left", "motion/18"):
        if source == "seed":
            verify_seed_cycle(page)
        if source in ("eyes/left", "motion/18"):
            page.select_option("#state", source)
            page.wait_for_selector("#studio:not([aria-busy])")
            assert page.input_value("#state") == source
        previous = page.input_value("#seed")
        page.click("#randomSeed")
        page.wait_for_function("""previous =>
            document.querySelector('#studio:not([hidden]):not([aria-busy])') !== null &&
            document.querySelector('#seed').value !== previous
        """, arg=previous)
        result = page.evaluate("""() => new Promise(resolve => requestAnimationFrame(() =>
            requestAnimationFrame(() => {
                const {canvas, button, devices, hiddenChanges, start} = window.switchAudit;
                resolve({sameCanvas:canvas === document.querySelector('#viewport'),
                         sameButton:button === document.querySelector('#exportMenu > button'),
                         devices, hiddenChanges, ms:performance.now() - start});
            })))""")
        print("Randomise from", source, result, flush=True)
        assert result["sameButton"] and result["sameCanvas"] and not result["hiddenChanges"]
        assert result["devices"] == 0, f"WebGPU device recreated during {source} transitions"
        assert page.url.endswith("#seed=" + page.input_value("#seed"))
        assert page.input_value("#state").startswith("fat/") or not page.input_value("#state")
    assert not errors, errors


def run(url):
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="msedge", headless=True)
        try:
            exercise(browser.new_page(viewport={"width": 1536, "height": 980}), url)
        finally:
            browser.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", help="Existing loopback studio URL, without a seed fragment")
    args = parser.parse_args()
    OUT.mkdir(parents=True, exist_ok=True)
    if args.url:
        parsed = urlsplit(args.url)
        if (parsed.scheme not in ("http", "https") or parsed.hostname not in ("localhost", "127.0.0.1", "::1")
                or parsed.fragment):
            parser.error("--url must point to a loopback studio without a fragment")
        run(args.url)
    else:
        with server(0, True) as httpd:
            threading.Thread(target=httpd.serve_forever, daemon=True).start()
            try:
                run(f"http://127.0.0.1:{httpd.server_port}/")
            finally:
                httpd.shutdown()
