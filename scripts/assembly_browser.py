"""Run the actual whole-assembly renderer and tools in a disposable browser profile."""
import argparse
import threading
from playwright.sync_api import sync_playwright
from serve import ROOT, server


def exercise(page, url, tools, states):
    failures, requests = [], []
    page.on("console", lambda m: print(m.type, m.text[:180], flush=True))
    page.on("pageerror", lambda error: failures.append(str(error)))
    page.on("request", lambda r: requests.append(r.url))
    page.set_default_timeout(90000)
    page.goto(url+"#reference", wait_until="networkidle")
    assert page.is_disabled("#continue")
    assert not any(k in u for u in requests for k in ("/local/", "/pkg/", "assembly-agent"))
    assert page.request.get(url+"local/manifest.json").status == 403
    if tools:
        assert page.evaluate("async () => (await document.modelContext.getTools()).length") == 0
    page.check("#age")
    page.click("#continue")

    def ready():
        page.wait_for_function("""() => document.querySelector('#studio:not([hidden]):not([aria-busy])') !== null ||
                  document.querySelector('#entryStatus').classList.contains('error')""", timeout=90000)
        if not page.is_visible("#studio"):
            raise RuntimeError([page.inner_text("#entryStatus"), failures])
        assert page.inner_text("#meshes") == "2,164"
        assert page.inner_text("#triangles") == "24,886,457"
        assert page.inner_text("#vertices") == "12,471,853"
        assert page.inner_text("#resolution") == "457 / 457"
        assert "Sampled skin" in page.inner_text("#materials")
        assert page.inner_text("#strands") == "204,380"

    def screenshot(name):
        page.mouse.move(1, 1)
        page.evaluate("() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => r(true))))")
        page.screenshot(path=ROOT/".local"/f"body-{name}.png")
        return page.locator("#viewport").screenshot()

    ready()
    print("First frame", page.inner_text("#visible"), flush=True)
    assert "26 / 26" in page.inner_text("#visible")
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
        snapshots.append(screenshot(name))
    assert len(set(snapshots)) >= 6, "Layer or camera command produced no visible change"
    page.click("#all")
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
    print("States",page.locator("#state").inner_text(),flush=True)
    for key in states:
        if key.startswith("eyes/"):
            page.select_option("#focus", "head")
            page.click("#plus")
        page.click("label[for=viewSimulation]")
        if not page.is_visible("#state"):
            page.locator("summary", has_text="Pose and gaze").click()
        page.select_option("#state", key)
        ready()
        assert page.input_value("#state") == key
        if key.startswith("eyes/"):
            assert page.input_value("#focus") == "head"
        screenshot(key.replace("/", "-"))
        if key.startswith("motion/"):
            page.click("label[for=viewLayers]")
            page.click("#muscles")
            screenshot("muscle-" + key.split("/")[-1])
            page.click("#all")
    page.set_viewport_size({"width":390,"height":844})
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    screenshot("mobile")
    page.click("#lock")
    page.wait_for_selector("#gate")
    assert not page.is_checked("#age")
    assert not failures, failures
    print("Assembly browser checks passed",flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--channel", default="msedge")
    parser.add_argument("--tools", action="store_true")
    parser.add_argument("states", nargs="*")
    args = parser.parse_args()
    with server(0, True) as httpd, sync_playwright() as pw:
        threading.Thread(target=httpd.serve_forever, daemon=True).start()
        flags = ["--enable-features=WebMCPTesting", "--enable-blink-features=WebMCP,WebMCPTesting"]
        browser = pw.chromium.launch(channel=args.channel, headless=True, args=flags if args.tools else [])
        print(browser.version, flush=True)
        exercise(browser.new_page(viewport={"width":1536,"height":980}),
                 f"http://127.0.0.1:{httpd.server_port}/", args.tools, args.states)
        browser.close()
        httpd.shutdown()
