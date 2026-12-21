"""Generate local protected thumbnails through the gated whole-assembly viewer."""
from io import BytesIO

from PIL import Image
from serve import ROOT
from studio_browser import browser_parser, change_fat, run_browser, wait_for_design


def verify(png, seen):
    img = Image.open(BytesIO(png)).convert("RGB")
    if img.size != (330, 360) or img.getcolors(500) is not None:
        raise ValueError("Unexpected thumbnail size or blank frame")
    # Check a swatch of the dark, blue-tinted fabric above the leg split.
    core = img.crop((162, 193, 168, 197))
    pixels = core.load()
    for row in range(core.height):
        for col in range(core.width):
            r, _, b = pixels[col, row]
            if r >= 110 or b <= r:
                raise ValueError("Expected boxer briefs missing")
    if png in seen:
        raise ValueError("Duplicate frame")
    seen.add(png)


def generate(page, url):
    out = ROOT / ".local/presets"
    out.mkdir(exist_ok=True)
    page.set_default_timeout(90000)
    page.goto(url + "#assembly", wait_until="networkidle")
    assert page.is_disabled("#continue")
    assert page.request.get(url + "local/bake/full.json").status == 403
    page.check("#age")
    page.click("#continue")
    viewport = page.locator("#viewport")
    wait_for_design(page, "")
    seen = set()
    for fat in range(12, 33):
        if fat != 12:
            change_fat(page, fat)
        assert page.inner_text("#resolution") == "457 / 457"
        assert page.inner_text("#triangles") == "24,886,457"
        assert "26 / 26" in page.inner_text("#visible")
        page.locator("#stage .bar").evaluate_all("bars => bars.forEach(b => b.style.visibility='hidden')")
        page.mouse.move(1, 1)
        viewport.evaluate("""el => {
            Object.assign(el.style, {width:'330px',height:'360px',placeSelf:'center',translate:'none'});
            const r = el.getBoundingClientRect();
            el.style.translate = (Math.round(r.x)-r.x)+'px '+(Math.round(r.y)-r.y)+'px';
        }""")
        viewport.evaluate("""el => {
            if (el.width !== 1100 || el.height !== 1200) throw Error('Unexpected render resolution');
            const r = el.getBoundingClientRect();
            for (let y = r.top + 1; y < r.bottom; y += 8)
                for (let x = r.left + 1; x < r.right; x += 8)
                    if (document.elementFromPoint(x,y) !== el) throw Error('Obstructed viewport');
        }""")
        png = viewport.screenshot()
        verify(png, seen)
        (out / f"{fat}.png").write_bytes(png)
        print(f"Protected thumbnail saved for {fat}%", flush=True)


if __name__ == "__main__":
    run_browser(browser_parser(__doc__).parse_args(), generate)
