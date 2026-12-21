"""Measure a private Studio build in an isolated Edge process. No model readback."""
import argparse
import json
import threading
import time
from urllib.parse import urlsplit

import psutil
from layer_crosswalk import PRESETS
from playwright.sync_api import sync_playwright


def sample(browser, url, mbps=0, assembly=False):
    context = browser.new_context(viewport={"width": 1536, "height": 980})
    page = context.new_page()
    page.set_default_timeout(90000)
    page.on("pageerror", lambda e: print(str(e), flush=True))
    entry = "#assembly" if assembly else "#seed=838865"
    page.goto(url.rstrip("/") + "/" + entry)
    session = context.new_cdp_session(page)
    cdp = browser.new_browser_cdp_session()
    if mbps:
        # Apply the rate only to the model requests after loading the UI.
        session.send("Network.enable")
        session.send("Network.emulateNetworkConditions", {
            "offline": False, "latency": 0, "downloadThroughput": mbps * 125_000,
            "uploadThroughput": -1,
        })
    renderers = [psutil.Process(p["id"]) for p in cdp.send("SystemInfo.getProcessInfo")["processInfo"]
                 if p["type"] == "renderer"]

    def private():
        size = 0
        for process in renderers:
            try:
                size += process.memory_info().private
            except psutil.NoSuchProcess:
                pass
        return size

    stop = threading.Event()
    samples = []

    def poll():
        while not stop.is_set():
            samples.append(private())
            stop.wait(.02)

    thread = threading.Thread(target=poll)
    page.check("#age")
    page.evaluate("""() => {
      const click = document.querySelector('#continue');
      click.addEventListener('click', () => {window.start = performance.now()}, true);
      window.draws = [];
      const draw = GPURenderPassEncoder.prototype.drawIndexed;
      GPURenderPassEncoder.prototype.drawIndexed = function (...args) {
        window.draws.push(args[0] * (args[1] ?? 1));
        return draw.apply(this, args);
      };
      document.addEventListener('change', event => {
        if (event.target.id === 'fatValue') window.editStart = performance.now();
      }, true);
    }""")
    thread.start()
    try:
        page.click("#continue")
        page.wait_for_function("""() => !document.querySelector('#studio').hidden ||
             document.querySelector('#entryStatus').classList.contains('error')""")
        assert page.is_visible("#studio"), page.text_content("#entryStatus")
        stats = page.evaluate("""() => new Promise(resolve => requestAnimationFrame(() =>
          requestAnimationFrame(() => resolve({
            firstMs:Math.round(performance.now()-window.start),
            modelBytes:performance.getEntriesByType('resource')
              .filter(r => new URL(r.name).pathname.startsWith('/local/'))
              .reduce((n,r) => n + r.encodedBodySize,0),
            vertices:document.querySelector('#vertices').textContent,
            triangles:document.querySelector('#triangles').textContent,
            visible:document.querySelector('#visible').textContent,
            layerMask:Number(document.querySelector('#studio').dataset.layerMask),
            gpuGeometry:document.querySelector('#studio').dataset.gpuBytes,
          }))))""")
        stats["modelDownloadMbps"] = mbps or None
        stats["entry"] = entry
        mask = PRESETS["all" if assembly else "skin"]
        assert stats["visible"] == f"{mask.bit_count()} / 26 visible" and stats["layerMask"] == mask
        # These labels report the catalog. The draw probe below counts submissions.
        assert stats["vertices"] == "12,471,853" and stats["triangles"] == "24,886,457"
        session.send("HeapProfiler.collectGarbage")
        time.sleep(.4)
        stats["wasmCapacity"] = page.evaluate("""async () => {
            const host = await import('./pkg/human_host.js');
            return (await host.default()).memory.buffer.byteLength;
        }""")
        stats["heap"] = session.send("Runtime.getHeapUsage")
        stats["rendererPrivate"] = private()
        stats["peakRendererPrivate"] = max(samples)
        stats["rendererBaseline"] = samples[0]
    finally:
        stop.set()
        thread.join()
    stats["draws"] = {}
    for focus in ("head", "full"):
        page.evaluate("window.draws.length = 0")
        page.select_option("#focus", focus)
        page.wait_for_function("() => window.draws.length > 0")
        stats["draws"][focus] = page.evaluate("""() => ({
            calls:window.draws.length, triangles:window.draws.reduce((n,v)=>n+v,0)/3})""")
    page.evaluate("""() => { document.querySelector('#fatPercent').closest('details').open=true; }""")
    stats["fatEditMs"] = []
    for level in (31, 17, 28, 14):
        page.fill("#fatValue", str(level))
        page.press("#fatValue", "Tab")
        page.wait_for_function("""level => {
            const s = document.querySelector('#studio');
            return !s.hasAttribute('aria-busy') &&
                (s.dataset.state ?? document.querySelector('#state')?.value) === 'fat/'+level;
        }""", arg=level)
        stats["fatEditMs"].append(page.evaluate("""() => new Promise(resolve =>
            requestAnimationFrame(() => requestAnimationFrame(() =>
                resolve(Math.round(performance.now() - window.editStart)))))"""))
    session.send("HeapProfiler.collectGarbage")
    stats["afterEdits"] = session.send("Runtime.getHeapUsage")
    context.close()
    cdp.detach()
    return stats


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", default="http://127.0.0.1:8348")
    parser.add_argument("--runs", type=int, default=1)
    parser.add_argument("--assembly", action="store_true",
                        help="Profile the original 26-layer assembly instead of the seeded exterior")
    parser.add_argument("--mbps", type=int, default=0,
                        help="Edge download limit in decimal Mbit/s after the editor page loads")
    args = parser.parse_args()
    if args.mbps < 0 or args.runs < 1:
        parser.error("Use a nonnegative download limit and at least one run")
    if urlsplit(args.url).hostname not in {"localhost", "127.0.0.1"}:
        parser.error("Local studio only")
    with sync_playwright() as pw:
        for _ in range(args.runs):
            edge = pw.chromium.launch(channel="msedge", headless=True)
            try:
                print(json.dumps(sample(edge, args.url, args.mbps, args.assembly), allow_nan=False), flush=True)
            finally:
                edge.close()
