"""Verify concurrent layer changes and WebMCP in the unlocked local studio.

Use a browser with WebMCPTesting. Pass --split for separate exterior and T02 files.
No model data or screenshots are written to disk.
"""
from collections import Counter
from urllib.parse import urlsplit

from lazy_browser import ADIPOSE, PROBE, SKIN, selected, toggle
from studio_browser import (
    browser_parser,
    change_fat,
    run_browser,
    verify_gate,
    wait_for_design,
    wait_for_frame,
    wait_for_preset,
)
from zero_download import ADIPOSE as ADIPOSE_REST
from zero_download import ADIPOSE_14, EDIT, EXTERIOR, EXTERIOR_14, EYES, MANIFEST

CARTILAGE = 1 << 11
JOINTS = 1 << 13
LYMPHATIC = 1 << 16
FASCIA = 1 << 20
VIEWPORT = "/local/bake/viewport.json"
EXTERIOR_23 = "/local/bake/exterior-23.bin"
ADIPOSE_23 = "/local/bake/adipose-23.bin"
FAT_23 = "/local/fat/23.bin"


def files(doc, mask):
    """Only non-generated mesh layers are selected in this test."""
    return [f"/local/bake/{doc['lod']}-{i:03d}.bin" for i, chunk in enumerate(doc["chunks"])
            if any(mask & (1 << draw["layer"]) for draw in chunk["pages"])]


def exercise(page, url, split):
    requests, errors = [], []
    page.set_default_timeout(60_000)
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda r: requests.append(r))
    page.route("**/*", lambda r: r.continue_() if r.request.url.startswith(url) else r.abort())

    def paths():
        return [urlsplit(r.url).path for r in requests]

    def committed():
        return int(page.get_attribute("#studio", "data-layer-mask"))

    def check(stage, mask, expected, devices=1):
        page.wait_for_selector("#layerPanel:not([aria-busy])", state="attached")
        wait_for_frame(page)
        status = page.text_content("#layerStatus").strip()
        stats = page.evaluate("lazyAudit")
        assert not status and not errors and not stats["errors"], (stage, status, errors, stats)
        assert stats["devices"] == devices and stats["indices"] > 0, (stage, stats)
        assert committed() == selected(page) == mask, (stage, committed(), selected(page))
        assert page.text_content("#visible") == f"{mask.bit_count()} / 26 visible"
        assert all(r.headers.get("x-assembly-intent") == "accepted" for r in requests)
        assert Counter(paths()) == Counter(expected), (stage, paths(), expected)
        print(stage, mask, paths(), flush=True)
        requests.clear()

    def hold(path, action):
        intercepted = []
        page.route("**" + path, lambda r: intercepted.append(r), times=1)
        with page.expect_request("**" + path):
            action()
        page.wait_for_selector('#layerPanel[aria-busy="true"]', state="attached")
        return intercepted[0]

    page.goto(url + "#reference", wait_until="networkidle")
    verify_gate(page, paths())
    requests.clear()
    assert page.evaluate("async () => (await document.modelContext.getTools()).length") == 0
    page.evaluate(PROBE)
    page.check("#age")
    with page.expect_response("**" + MANIFEST) as manifest:
        page.click("#continue")
    full = manifest.value.json()
    wait_for_design(page, "")
    wait_for_preset(page, "skin")
    template = EXTERIOR if split else EDIT
    check("Exterior", SKIN, [MANIFEST, template, EYES, *files(full, SKIN)])

    page.wait_for_function("() => document.querySelector('#agent').textContent === 'WebMCP ready'")
    page.evaluate("""async () => {
        const api = document.modelContext, tools = await api.getTools();
        async function call(name, extra = {}) {
            const tool = tools.find(t => t.name === name);
            const result = await api.executeTool(tool, {v:1, project:"assembly", ...extra});
            return typeof result === 'string' ? JSON.parse(result) : result;
        }
        window.inspectView = async () => (await call("human_inspect")).view;
        window.setMask = mask => call("human_view_set", {yaw:0, pitch:0, zoom:1, mask});
    }""")
    assert not page.evaluate("async () => (await setMask(0)).ok")
    check("Invalid mask rejected", SKIN, [])

    # Inspection must continue to report the old view throughout a network wait.
    exterior = SKIN | FASCIA
    fascia, = files(full, FASCIA)
    pending = hold(fascia, lambda: page.evaluate("m => { window.reply = setMask(m) }", exterior))
    assert committed() == page.evaluate("async () => (await inspectView()).mask") == SKIN
    pending.continue_()
    reply = page.evaluate("window.reply")
    assert reply["ok"] and reply["view"]["mask"] == exterior, reply
    check("WebMCP view committed", exterior, [fascia])

    # The second click still needs the first read. Retain it and allow camera
    # movement while both layers are pending.
    page.click("label[for=viewLayers]")
    first, = files(full, CARTILAGE)
    pending = hold(first, lambda: toggle(page, CARTILAGE))
    second, = files(full, JOINTS)
    with page.expect_request("**" + second):
        toggle(page, JOINTS)
    page.click("#back")
    wait_for_frame(page)
    combined = exterior | CARTILAGE | JOINTS
    assert selected(page) == combined and committed() == exterior
    assert page.get_attribute("#back", "aria-pressed") == "true"
    pending.continue_()
    check("Overlapping reads", combined, [first, second])
    assert page.get_attribute("#back", "aria-pressed") == "true"

    # A composition change should leave the pending layer alone. A detail
    # switch must cancel it and restore only the last committed selection.
    path, = files(full, LYMPHATIC)
    pending = hold(path, lambda: toggle(page, LYMPHATIC))
    page.click("label[for=viewSimulation]")
    change_fat(page, 23)
    assert page.get_attribute("#layerPanel", "aria-busy") == "true"
    assert committed() == combined and selected(page) == combined | LYMPHATIC
    with page.expect_response("**" + VIEWPORT) as manifest:
        page.select_option("#detail", "viewport")
    page.wait_for_function("path => lazyAudit.aborted.includes(path)", arg=path)
    pending.abort()
    wait_for_design(page, "fat/23")
    viewport = manifest.value.json()
    composition = EXTERIOR_23 if split else FAT_23
    expected = [path, composition, VIEWPORT, template, composition, EYES]
    check("Detail change", combined, [*expected, *files(viewport, combined)], devices=2)
    assert page.get_attribute("#back", "aria-pressed") == "true"
    assert page.evaluate("async () => (await inspectView()).mask") == combined

    if split:
        # A checkbox supersedes a pending WebMCP reveal. Reuse both T02
        # downloads until a composition edit invalidates only the pending delta.
        reveal = combined | ADIPOSE
        with page.expect_request("**" + ADIPOSE_REST):
            pending = hold(ADIPOSE_23, lambda: page.evaluate("m => { window.reply = setMask(m) }", reveal))
        page.click("label[for=viewLayers]")
        toggle(page, LYMPHATIC)
        overlap = reveal | LYMPHATIC
        assert selected(page) == overlap and committed() == combined
        page.click("label[for=viewSimulation]")
        change_fat(page, 14)
        page.wait_for_function("path => lazyAudit.aborted.includes(path)", arg=ADIPOSE_23)
        pending.abort()
        stale = page.evaluate("window.reply")
        assert not stale["ok"] and stale["error"]["committed"] is False, stale
        expected = [ADIPOSE_REST, ADIPOSE_23, EXTERIOR_14, ADIPOSE_14, *files(viewport, LYMPHATIC)]
        check("Superseded WebMCP reveal", overlap, expected, devices=2)
        assert page.get_attribute("#back", "aria-pressed") == "true"

        # Reuse the verified rest template after an edit, then switch
        # detail with T02 visible to exercise the complete model stream.
        assert page.evaluate("m => setMask(m)", combined)["ok"]
        change_fat(page, 23)
        check("Hidden composition", combined, [EXTERIOR_23], devices=2)
        pending = hold(ADIPOSE_23, lambda: page.evaluate("m => { window.reply = setMask(m) }", reveal))
        assert page.evaluate("async () => (await inspectView()).mask") == combined
        pending.continue_()
        reply = page.evaluate("window.reply")
        assert reply["ok"] and reply["view"]["mask"] == reveal, reply
        check("WebMCP adipose reveal", reveal, [ADIPOSE_23], devices=2)
        page.select_option("#detail", "full")
        wait_for_design(page, "fat/23")
        expected = [MANIFEST, EDIT, FAT_23, EYES, *files(full, reveal)]
        check("Visible adipose detail change", reveal, expected, devices=3)
    print("Concurrent layer checks passed.", flush=True)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run without -O to keep browser assertions enabled")
    parser = browser_parser(__doc__)
    parser.add_argument("--split", action="store_true", help="Expect dedicated exterior and adipose reads")
    parser.set_defaults(tools=True)
    args = parser.parse_args()
    run_browser(args, exercise, args.split)
