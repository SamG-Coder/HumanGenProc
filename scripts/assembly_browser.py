"""Run the actual whole-assembly renderer and tools in a disposable browser profile."""
from math import ceil, floor
from urllib.parse import urlsplit

from PIL import Image, ImageChops
from serve import ROOT
from studio_browser import (
    browser_parser,
    change_fat,
    run_browser,
    verify_gate,
    wait_for_design,
    wait_for_frame,
    wait_for_preset,
)


def check_toolbars(page):
    """Project the protected model raster into the real CSS canvas at each size."""
    def view(preset):
        page.click("#" + preset)
        wait_for_preset(page, preset)
        page.click("#exportMenu > button")
        with page.expect_download() as result:
            page.click('[data-format="png"]')
        with Image.open(result.value.path()) as image:
            return image.convert("L")

    page.click("#reset")
    page.click("label[for=viewLayers]")
    # The backdrop is identical for both layer selections. Their difference
    # isolates occupied pixels, including the scalp and both feet.
    occupied = ImageChops.difference(view("skeleton"), view("all")).point(lambda v: 255 if v > 2 else 0)
    assert occupied.size == (1100, 1200) and occupied.getbbox()
    page.click("label[for=viewSimulation]")
    page.evaluate("window.scrollTo(0, 0)")
    for width, height in ((1536, 980), (1280, 720), (1121, 720), (960, 720),
                          (768, 1024), (320, 568), (390, 844)):
        page.set_viewport_size({"width": width, "height": height})
        wait_for_frame(page)
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth"), width
        canvas = page.locator("#viewport").bounding_box()
        scale = min(canvas["width"] / occupied.width, canvas["height"] / occupied.height)
        x = canvas["x"] + (canvas["width"] - scale * occupied.width) / 2
        y = canvas["y"] + (canvas["height"] - scale * occupied.height) / 2
        # The lower strip is transparent between its separate control groups.
        controls = page.locator("#stage .bar:first-child, #stage .bar:last-child > :visible").all()
        assert len(controls) >= 3
        for i, control in enumerate(controls):
            rect = control.bounding_box()
            left = (rect["x"] - x) / scale
            top = (rect["y"] - y) / scale
            area = (floor(left), floor(top), ceil(left + rect["width"] / scale),
                    ceil(top + rect["height"] / scale))
            assert not occupied.crop(area).getbbox(), ("Toolbar covers model", width, height, i, area)


def exercise(page, url, tools, states):
    failures, requests = [], []
    page.on("console", lambda m: print(m.type, m.text[:180], flush=True))
    page.on("pageerror", lambda error: failures.append(str(error)))
    page.on("request", lambda r: requests.append(urlsplit(r.url).path))
    page.set_default_timeout(90000)
    page.goto(url+"#assembly", wait_until="networkidle")
    verify_gate(page, requests)
    assert page.request.get(url+"local/bake/full.json").status == 403
    if tools:
        assert page.evaluate("async () => (await document.modelContext.getTools()).length") == 0
    page.check("#age")
    page.click("#continue")

    def ready():
        wait_for_design(page)
        assert page.inner_text("#meshes") == "2,164"
        assert page.inner_text("#triangles") == "24,886,457"
        assert page.inner_text("#vertices") == "12,471,853"
        assert page.inner_text("#resolution") == "457 / 457"
        assert "Sampled skin" in page.inner_text("#materials")
        assert page.inner_text("#strands") == "204,380"

    def screenshot(name):
        page.mouse.move(1, 1)
        wait_for_frame(page)
        page.screenshot(path=ROOT/".local"/f"body-{name}.png")
        return page.locator("#viewport").screenshot()

    ready()
    print("First frame", page.inner_text("#visible"), flush=True)
    wait_for_preset(page, "all")
    assert "/local/bake/eyes.bin" not in requests
    assert page.text_content("#privacyStatus") == "Boxer briefs"
    snapshots = [screenshot("all")]
    # Preserve the actual WebGPU raster size for the Cycles comparison.
    directory = ROOT / ".local/appearance"
    directory.mkdir(exist_ok=True)
    page.set_viewport_size({"width": 2000,"height": 1580})
    page.locator("#viewport").evaluate("el => {el.style.width='1100px';el.style.height='1200px';el.style.placeSelf='center';const r=el.getBoundingClientRect();el.style.translate=(Math.round(r.x)-r.x)+'px '+(Math.round(r.y)-r.y)+'px'}")
    bars = page.locator("#stage .bar")
    bars.evaluate_all("nodes => nodes.forEach(n => n.style.visibility='hidden')")
    for preset, name in (("full", "body"), ("head", "head")):
        page.locator("#focus").evaluate("(n,key)=>{n.value=key;n.dispatchEvent(new Event('change'))}",preset)
        page.locator("#viewport").screenshot(path=directory / f"web-{name}.png")
    bars.evaluate_all("nodes => nodes.forEach(n => n.style.removeProperty('visibility'))")
    page.click("#reset")
    page.locator("#viewport").evaluate("el=>el.removeAttribute('style')")
    page.set_viewport_size({"width": 1536,"height": 980})
    page.click("label[for=viewLayers]")
    for name in ("skeleton", "muscles", "organs", "skin", "side", "back"):
        page.click("#"+name)
        if name not in ("side", "back"):
            wait_for_preset(page, name)
        snapshots.append(screenshot(name))
    assert len(set(snapshots)) >= 6, "Layer or camera command produced no visible change"
    assert requests.count("/local/bake/eyes.bin") == 1
    page.click("#all")
    wait_for_preset(page, "all")
    page.click("#front")
    assert screenshot("restore") == snapshots[0], "Original frame did not reproduce"
    if tools:
        result = page.evaluate("""async () => {
            const api=document.modelContext, tools=await api.getTools();
            async function run(name, extra) {
                const tool=tools.find(t=>t.name===name);
                const r=await api.executeTool(tool,{v:1,project:'assembly',...extra});
                return typeof r==='string' ? JSON.parse(r) : r;
            }
            const initial=await run('human_inspect', {});
            const view={yaw:0,pitch:0,zoom:1,mask:67108863};
            const invalid=await run('human_view_set',{...view,mask:0});
            const side=await run('human_view_set',{...view,yaw:1.2});
            const restored=await run('human_view_set',view);
            return [initial.layers.length,invalid.ok,side.ok,restored.ok];
        }""")
        assert result == [25, False, True, True], result
    page.click("label[for=viewSimulation]")
    for key in states:
        change_fat(page, int(key.removeprefix("fat/")))
        ready()
        screenshot(key.replace("/", "-"))
    check_toolbars(page)
    screenshot("mobile")
    page.click("#lock")
    page.wait_for_selector("#gate")
    assert not page.is_checked("#age")
    assert not failures, failures
    print("Assembly browser checks passed",flush=True)


if __name__ == "__main__":
    parser = browser_parser(__doc__)
    parser.add_argument("--tools", action="store_true")
    parser.add_argument("states", nargs="*", metavar="fat/NN", help="Rest compositions between fat/12 and fat/32")
    args = parser.parse_args()
    if set(args.states) - {f"fat/{n}" for n in range(12, 33)}:
        parser.error("Each state must be a rest composition, fat/12 through fat/32")
    run_browser(args, exercise, args.tools, args.states)
