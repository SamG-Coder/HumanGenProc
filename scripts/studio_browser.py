"""Private Edge smoke tests for the seeded full-detail studio."""
from io import BytesIO
import threading
from PIL import Image, ImageChops
from playwright.sync_api import sync_playwright
from serve import ROOT, server


def verify_replay(before, after):
    # Multisample resolution can move a colour by one display code at an edge.
    # Enforce both a worst-channel bound and a strict changed-pixel budget.
    a, b = (Image.open(BytesIO(image)).convert("RGB") for image in (before, after))
    assert a.size == b.size
    delta = ImageChops.difference(a, b)
    maximum = max(pair[1] for pair in delta.getextrema())
    changed = sum(sum(band.histogram()[1:]) for band in delta.split())
    print("Replay max channel delta", maximum, "changed channels", changed, flush=True)
    assert maximum <= 1 and changed <= 64


def exercise(page, url):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.set_default_timeout(60000)
    page.goto(url)
    page.check("#age")
    page.click("#continue")

    def ready():
        page.wait_for_function("""() => !document.querySelector('#studio').hidden ||
            document.querySelector('#entryStatus').classList.contains('error')""")
        assert page.is_visible("#studio"), page.inner_text("#entryStatus")
        assert page.inner_text("#resolution") == "457 / 457"
        assert page.inner_text("#vertices") == "12,471,853"
        assert page.inner_text("#triangles") == "24,886,457"
        page.wait_for_function("""() => document.querySelectorAll('#malePresets img').length === 21""")
        assert not errors, errors

    def capture(name):
        page.mouse.move(1, 1)
        page.screenshot(path=ROOT / ".local" / f"studio-{name}.png")
        return page.locator("#viewport").screenshot()

    def edit(field, value):
        page.fill("#" + field, str(value))
        page.locator("#" + field).press("Tab")

    ready()
    assert page.input_value("#seed").isdigit()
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
    assert page.inner_text("#strands") == "204,380"
    page.click("#expandAll")
    edit("hairValue", 0)
    assert page.inner_text("#strands") == "188,020", page.inner_text("#hairResult")
    page.click('[data-reset="hair"]')
    assert page.inner_text("#strands") == "204,380"
    page.select_option("#focus","head")
    clean = capture("clean")
    page.check("#beardEnable")
    assert page.inner_text("#strands") == "210,363", page.inner_text("#beardResult")
    assert capture("beard") != clean
    edit("beardValue", 0)
    assert page.inner_text("#strands") == "204,380"
    edit("beardDays", 3)
    assert page.inner_text("#strands") == "210,363"
    assert capture("regrowth") != clean
    page.click("#groomReset")
    verify_replay(clean, capture("restored"))
    edit("dietDays", 7)
    assert "14,840" in page.inner_text("#dietResult")
    page.click("#compareHeight")
    assert page.input_value("#heightCm") == "175.8"
    assert "1.0142" in page.inner_text("#heightResult")
    page.click("#reset")
    edit("fatValue", 32)
    page.click("#fatApply")
    ready()
    assert page.input_value("#state") == "fat/32"
    capture("fat32")
    page.select_option("#muscleFrame","18")
    page.click("#muscleApply")
    ready()
    assert page.input_value("#state") == "motion/18"
    page.click("#inspectMuscle")
    assert page.get_attribute("#muscles","aria-pressed") == "true"
    capture("walk")
    page.locator("#library input[type=search]").fill("22")
    page.locator("#malePresets button:visible").click()
    ready()
    assert page.input_value("#state") == "fat/22" and page.url.endswith("#preset=22")
    assert page.input_value("#seed") == ""
    assert page.inner_text("#visible") == "26 / 26 visible"
    page.locator("#library input[type=search]").fill("")
    capture("preset22")
    assert not errors, errors
    print("Seed, reference reset, trims, regrowth, nutrition, height, fat and muscles passed.")


if __name__ == "__main__":
    with server(0, True) as httpd, sync_playwright() as pw:
        threading.Thread(target=httpd.serve_forever, daemon=True).start()
        browser = pw.chromium.launch(channel="msedge", headless=True)
        exercise(browser.new_page(viewport={"width":1536,"height":980}),
                 f"http://127.0.0.1:{httpd.server_port}/")
        browser.close()
        httpd.shutdown()
