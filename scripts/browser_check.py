"""Exercise the local editor in a disposable Chromium profile. Requires Playwright."""
import argparse
import json
import threading
from playwright.sync_api import sync_playwright
from serve import ROOT, server

LOCAL = ROOT / ".local"


def exercise_tools(page, reference):
    def call(tool, **args):
        return page.evaluate("""async ([name, input]) => {
            const api = document.modelContext;
            const tool = (await api.getTools()).find(t => t.name === name);
            const value = await api.executeTool(tool, input);
            return typeof value === 'string' ? JSON.parse(value) : value;
        }""", [tool, {"v": 1, "project": "chin", **args}])

    state = call("human_inspect")
    assert state["revision"] == 2
    operation = [{"op": "trim", "region": "beard.chin", "maxLengthMm": 3}]
    stale = call("human_groom_edit", requestId="old", revision=1, operations=operation)
    assert stale["error"]["code"] == "STALE_REVISION"
    proposal = call("human_groom_edit", requestId="preview1", revision=2, operations=operation)
    assert proposal["changedCount"] > 0
    if reference:
        assert proposal["changedCount"] == 1946
    for decision in ["decline", "apply"]:
        page.evaluate("""async input => {
          const api = document.modelContext;
          const tool = (await api.getTools()).find(t => t.name === 'human_preview_apply');
          window.result = api.executeTool(tool, input);
        }""", {"v": 1, "project": "chin", "revision": 2, "requestId": decision, "preview": proposal["preview"]})
        page.click(f'#approval button[value="{decision}"]')
        result = page.evaluate("async () => { const v=await window.result; return typeof v==='string'? JSON.parse(v):v; }")
        if decision == "decline":
            assert result["error"]["code"] == "DECLINED"
            assert call("human_inspect")["revision"] == 2
        else:
            assert result["ok"] and result["revision"] == 3
    page.click("#undo")
    assert call("human_inspect")["revision"] == 4
    print("WebMCP inspect, stale edit, trim, decline, approve and undo passed.")


def exercise(browser, url, reference, capture, tools):
    page = browser.new_page(viewport={"width": 1400, "height": 920})
    page.set_default_timeout(15000)
    page.on("console", lambda m: print(m.type, m.text[:220]))
    errors = []
    requests = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda request: requests.append(request.url))
    if capture:
        # Observe the real Rust instance used by the editor without altering its commands.
        def instrument(route):
            response = route.fetch()
            route.fulfill(response=response, body=response.text() + """
const openStudio = Studio.open;
Studio.open = async (...args) => {
    const instance = await openStudio(...args);
    window.readAudit = () => instance.audit_sample();
    return instance;
};""")
        page.route("**/pkg/human_host.js", instrument)
    page.goto(url, wait_until="networkidle")
    assert page.locator("#continue").is_disabled()
    assert not any(x in u for u in requests for x in ("pkg/", "chin.json", "agent.js"))
    if tools:
        assert page.evaluate("async () => (await document.modelContext.getTools()).length") == 0
    page.check("#age")
    page.click("#continue")
    page.wait_for_function("""() => !document.querySelector('#studio').hidden ||
                                    document.querySelector('#entryStatus').classList.contains('error')""")
    if page.is_hidden("#studio"):
        raise RuntimeError([page.inner_text("#entryStatus"), errors])
    page.wait_for_function("() => !document.querySelector('#agent').textContent.includes('pending')")
    print(browser.version, page.inner_text("#agent"), page.inner_text("#count"))
    assert ("Blender" in page.inner_text("#asset")) == reference
    path = "reference" if reference else "synthetic"
    data = {"uploads": []}
    views = {}
    for state, button in (("before", None), ("preview", "preview"), ("applied", "apply"), ("undone", "undo")):
        if button:
            page.click("#" + button)
        page.evaluate("() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => r(true))))")
        if capture:
            row = json.loads(page.evaluate("() => window.readAudit()"))
            data[state] = row["patch"]
            data["uploads"].append(row["uploads"])
        if state == "preview":
            assert page.is_enabled("#apply")
            if reference:
                assert page.inner_text("#changed").replace(",", "") == "1946"
        views[state] = page.locator("#viewport").screenshot()
        page.screenshot(path=LOCAL / f"{path}-{state}.png")
    assert views["before"] != views["preview"], "Trim did not change visible pixels"
    assert views["applied"] == views["preview"], "Applying changed the approved render"
    assert views["undone"] == views["before"], "Undo did not restore the original render"
    assert page.inner_text("#revision") == "Rev 2"
    if capture:
        (LOCAL / "web.json").write_text(json.dumps(data, separators=(",", ":")), encoding="utf8")
    page.click("#preview")
    page.click("#compare")
    assert page.is_disabled("#apply")
    page.click("#cancel")
    assert page.inner_text("#revision") == "Rev 2"
    page.click("#plus")
    page.wait_for_function("() => document.querySelector('#zoom').textContent === '120%'")
    if capture:
        camera = json.loads(page.evaluate("() => window.readAudit()"))
        page.click("#home")
        page.evaluate("() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => r(true))))")
        restored = json.loads(page.evaluate("() => window.readAudit()"))
        assert camera["uploads"][:2] == restored["uploads"][:2]
        assert camera["uploads"][2] < restored["uploads"][2]
    if tools:
        exercise_tools(page, reference)
    page.set_viewport_size({"width": 390, "height": 844})
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    page.screenshot(path=LOCAL / f"{path}-mobile.png", full_page=True)
    page.click("#lock")
    page.wait_for_selector("#gate")
    assert not page.is_checked("#age")
    assert not errors, errors
    page.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--channel", default="msedge")
    parser.add_argument("--tools", action="store_true", help="enable WebMCP in the disposable browser")
    parser.add_argument("--reference", action="store_true")
    parser.add_argument("--capture", action="store_true", help="requires --reference and audit feature")
    args = parser.parse_args()
    if args.capture and not args.reference:
        parser.error("capture requires --reference")
    LOCAL.mkdir(exist_ok=True)
    with server(0, args.reference) as httpd, sync_playwright() as pw:
        threading.Thread(target=httpd.serve_forever, daemon=True).start()
        flags = ["--enable-features=WebMCPTesting", "--enable-blink-features=WebMCP,WebMCPTesting"]
        browser = pw.chromium.launch(channel=args.channel, headless=True, args=flags if args.tools else [])
        url = f"http://127.0.0.1:{httpd.server_port}/"
        exercise(browser, url + "groom.html" + ("?reference" if args.reference else ""), args.reference, args.capture, args.tools)
        browser.close()
        httpd.shutdown()
