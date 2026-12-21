"""Check in-place appearance, seed replay and motion on the actual WebGPU canvas."""
import json
from urllib.parse import urlsplit

from studio_browser import (browser_parser, change_fat, frame_difference, run_browser, verify_replay,
                            wait_for_design, wait_for_frame, wait_for_preset)


def exercise(page, url, split):
    page.set_default_timeout(45000)
    errors, reads = [], []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda req: reads.append(urlsplit(req.url).path))
    page.goto(url + "#seed=838865")
    wait_for_design(page, "fat/14")
    wait_for_preset(page, "skin")
    page.evaluate("() => window.originalCanvas = document.querySelector('#viewport')")
    reads.clear()

    def frame():
        wait_for_frame(page)
        page.click("#exportToggle")
        with page.expect_download() as download:
            page.click('[data-format="png"]')
        return download.value.path().read_bytes()

    def edit(field, value):
        page.locator("#" + field).evaluate("""(el,n) => {
            el.value = n; el.dispatchEvent(new Event('input',{bubbles:true}));
        }""", value)

    def changed(a, b, field):
        peak, n = frame_difference(a, b)
        assert peak > 3 and n > 100, (field, peak, n)

    def settings():
        page.click("#exportToggle")
        with page.expect_download() as download:
            page.click('[data-format="json"]')
        data = json.loads(download.value.path().read_bytes())
        assert "motion" not in data
        return data["controls"]["appearance"]

    def choose(tab):
        page.click(f'label[for="{tab}"]')

    seed = settings()
    page.click("#faceSection > summary")
    page.click("#inspectFace")
    original = frame()
    # A viewport export is a known aligned target. Map pixels must stay out of exports.
    page.click("#compareSection summary")
    page.set_input_files("#compareFile", {"name": "aligned.png", "mimeType": "image/png", "buffer": original})
    page.wait_for_selector("#headMap")
    page.select_option("#compareMode", index=1)
    page.wait_for_function("() => document.querySelector('#compareResult').textContent.includes('mean RGB')")
    assert float(page.inner_text("#compareResult").split("%")[0]) < 1
    verify_replay(original, frame())
    edit("compareX", 15)
    page.wait_for_function("() => parseFloat(document.querySelector('#compareResult').textContent) > 1")
    page.select_option("#compareMode", index=2)
    page.wait_for_function("() => document.querySelector('#compareResult').textContent.includes('edges unmatched')")
    assert float(page.inner_text("#compareResult").split("%")[0]) > 0
    page.click("#compareClear")
    assert page.is_hidden("#headMap")
    page.click("#compareSection summary")
    for field in ("faceWidth", "jawWidth", "chinLength", "cheekbones",
                  "noseWidth", "noseDepth", "browHeight", "eyeSpacing", *(f"region{i}" for i in range(60))):
        old = page.input_value("#" + field)
        minimum = int(page.locator("#" + field).get_attribute("min"))
        edit(field, 100 if int(old) <= (minimum + 100) / 2 else minimum)
        changed(original, frame(), field)
        edit(field, old)
    verify_replay(original, frame())
    page.click("#skinSection > summary")
    page.click("#iris1")
    blue = frame()
    page.click("#iris5")
    brown = frame()
    changed(blue, brown, "iris")
    edit("freckles", 0)
    clean = frame()
    edit("freckles", 100)
    changed(clean, frame(), "freckles")
    page.click("#scalpSection > summary")
    def previews():
        page.wait_for_function("() => document.querySelectorAll('.looks canvas[data-ready]').length === 32")
        return page.locator("#cut0 canvas").evaluate("canvas => canvas.toDataURL()")

    before_grid, before_settings = frame(), settings()
    page.click("#groomLibrary > summary")
    previews()
    verify_replay(before_grid, frame())
    assert before_settings == settings()
    # Watch actual canvas writes. The clicked category must remain untouched.
    page.evaluate("""() => {
        const ctx = CanvasRenderingContext2D.prototype;
        const draw = ctx.drawImage;
        window.cardWrites = [];
        ctx.drawImage = function(...args) {
            const group = this.canvas.closest('.looks');
            if (group) cardWrites.push(group.id);
            return draw.apply(this, args);
        };
    }""")

    def check_card(selector, group, expected):
        page.locator(selector).evaluate("el => el.scrollIntoView({block:'center'})")
        top = page.evaluate("""() => {
            cardWrites.length = 0;
            const list = document.getElementById('lookScroll');
            if (list.scrollHeight <= list.clientHeight) throw Error('Unbounded gallery');
            return list.scrollTop;
        }""")
        page.click(selector)
        previews()
        assert page.get_attribute(selector, "aria-pressed") == "true"
        writes = page.evaluate("cardWrites")
        assert group not in writes and len(writes) == expected, writes
        assert page.locator("#lookScroll").evaluate("el => el.scrollTop") == top

    check_card("#cut9", "hairLooks", 13)
    check_card("#cut9", "hairLooks", 0)
    page.click("#cut0")
    assert page.text_content("#scalpStrands") == "0"
    previous = frame()
    for control in (*(f"cut{i}" for i in range(1, 12)), "pigment1", "pigment5"):
        page.click("#" + control)
        assert int(page.text_content("#scalpStrands").replace(",", "")) > 50000
        current = frame()
        changed(previous, current, control)
        previous = current

    page.click("#garmentSection > summary")
    page.click("#showBody")
    page.click("#knit0")
    page.click("#dye0")
    previous = frame()
    for control in ("knit1", "knit2", "dye4"):
        page.click("#" + control)
        current = frame()
        changed(previous, current, control)
        previous = current
    look = settings()
    assert (look["haircut"], look["pigment"], look["knit"], look["dye"]) == (11, 5, 2, 4)
    assert (look["iris"], look["freckles"]) == (5, 100)

    page.click("#side")
    at_rest = frame()
    choose("viewMotion")
    page.wait_for_function("() => Number(document.querySelector('#motionScrub').value)>0")
    page.click("#motionPlay")
    assert page.get_attribute("#motionPanel", "data-state") == "paused"
    page.select_option("#motionSpeed", "0.5")
    for name in ("motionWalk", "motionIdle", "motionLook"):
        choose(name)
        edit("motionScrub", 0.34)
        first = frame()
        changed(at_rest, first, name)
        edit("motionScrub", 0.78)
        changed(first, frame(), name)
        edit("motionScrub", 0.34)
        verify_replay(first, frame())
    choose("viewLayers")
    verify_replay(first, frame())
    choose("viewSimulation")
    verify_replay(at_rest, frame())
    if not page.is_visible("#inspectBeard"):
        page.locator("#simulation > details").filter(has=page.locator("#inspectBeard")).locator("summary").first.click()
    page.click("#inspectBeard")
    wait_for_preset(page, "skin")
    model_reads = [path for path in reads if path.startswith("/local/")]
    assert model_reads == (["/local/bake/walk.bin"] if split else []), model_reads
    change_fat(page, 32)
    assert settings() == look
    page.click("#front")
    page.click("#applySeed")
    wait_for_design(page, "fat/14")
    assert settings() == seed
    verify_replay(original, frame())
    page.fill("#findPreset", "silver")
    assert page.locator("#characters button:visible").count() == 1
    page.click("#layout")
    assert page.locator("#characters.compact").count() == 1
    page.fill("#findPreset", "")
    page.click("#layout")
    page.click("#toggleLibrary")
    assert page.is_hidden("#library")
    page.click("#toggleLibrary")
    profiles = set()
    for index in range(1, 11):
        page.click(f"#preset{index - 1}")
        page.wait_for_function("h => location.hash === h", arg=f"#english-1300s={index:02}")
        wait_for_design(page)
        appearance = settings()
        assert len(appearance["sculpt"]) == 16
        assert all(0 <= n <= 100 for n in appearance["sculpt"][12:])
        assert len(appearance["detail"]) == 8
        assert any(appearance["detail"][4:])
        profiles.add(appearance["scalpProfile"])
    assert profiles == {0, 2, 3, 4, 5, 6}
    page.click("#hairLooks0")
    restyled = settings()
    assert restyled["scalpProfile"] == 2
    assert {**appearance, "haircut": 3, "scalpProfile": 2} == restyled
    page.click("#beardLooks5")
    assert page.is_checked("#beardEnable") and page.input_value("#beardStyle") == "3"
    assert page.input_value("#beardMm") == "18.5"
    assert settings() == restyled
    beard_preview = previews()
    check_card("#beardLooks1", "beardLooks", 24)
    assert previews() != beard_preview
    page.click("#browLooks2")
    assert page.locator("#browStyle").evaluate("el => el.selectedIndex") == 2
    assert not page.is_checked("#beardEnable")
    assert page.evaluate("() => originalCanvas === document.querySelector('#viewport')")
    assert not errors, errors
    print("Appearance controls, three motion clips, body edit and seed replay passed.")


if __name__ == "__main__":
    parser = browser_parser(__doc__)
    parser.add_argument("--split", action="store_true")
    args = parser.parse_args()
    run_browser(args, exercise, args.split)
