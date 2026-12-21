"""Exercise the private generated studio's on-demand layers in fresh Edge contexts.

Measure encoded model response bodies and WebGPU geometry separately. Viewport
comparisons stay in memory. No model buffers, images or browser profile are saved.
"""
from collections import Counter
from dataclasses import dataclass
from io import BytesIO
import json
from urllib.parse import urlsplit

from PIL import Image, ImageChops
from playwright.sync_api import sync_playwright

from layer_crosswalk import PRESETS
from studio_browser import (browser_parser, change_fat, studio_url, verify_gate, verify_replay,
                            wait_for_design, wait_for_frame)
from zero_download import EDIT, FULL, GENERATED_BITS, MANIFEST, body_size

EYES = "/local/bake/eyes.bin"
EYE_BYTES = 242_496
EYE_TRIANGLES = 13_112
GARMENT_TRIANGLES = 24_960
ADIPOSE = 1 << 12
SKIN = PRESETS["skin"]
ALL = PRESETS["all"]

# Count the buffers actually bound in one canvas frame. A static chunk can
# supply both vertices and indices for many pages. Hair shares index buffers.
# Keep only weak references so this probe cannot make geometry stay resident.
PROBE = """() => {
    const stats = window.lazyAudit = {devices: 0, errors: [], aborted: []};
    const request = GPUAdapter.prototype.requestDevice;
    GPUAdapter.prototype.requestDevice = async function(...args) {
        const device = await request.apply(this, args);
        stats.devices++;
        device.addEventListener('uncapturederror', e => stats.errors.push(e.error.message));
        return device;
    };
    let bound;
    const acquire = GPUCanvasContext.prototype.getCurrentTexture;
    GPUCanvasContext.prototype.getCurrentTexture = function(...args) {
        bound = new WeakSet();
        stats.boundBytes = stats.indices = 0;
        return acquire.apply(this, args);
    };
    const proto = GPURenderPassEncoder.prototype;
    for (const [method, slot] of [['setVertexBuffer', 1], ['setIndexBuffer', 0]]) {
        const bind = proto[method];
        proto[method] = function(...args) {
            const buffer = args[slot];
            if (buffer && !bound.has(buffer)) {
                bound.add(buffer);
                stats.boundBytes += buffer.size;
            }
            return bind.apply(this, args);
        };
    }
    const draw = proto.drawIndexed;
    proto.drawIndexed = function(...args) {
        stats.indices += args[0] * (args[1] ?? 1);
        return draw.apply(this, args);
    };
    const fetch = window.fetch;
    window.fetch = function(input, init) {
        const path = new URL(input, location.href).pathname;
        init?.signal?.addEventListener('abort', () => stats.aborted.push(path), {once:true});
        return fetch.apply(this, arguments);
    };
}"""


@dataclass
class Frame:
    gpu: int
    bound: int
    image: bytes

    def changed_from(self, previous):
        a, b = (Image.open(BytesIO(f.image)).convert("L") for f in (self, previous))
        changed = sum(ImageChops.difference(a, b).histogram()[8:])
        assert changed > 1000, ("Too few changed viewport pixels", changed)
        print("Changed viewport pixels (luma delta >= 8)", changed, flush=True)


def picture(page):
    page.mouse.move(1, 1)
    wait_for_frame(page)
    image = page.locator("#viewport").screenshot(style="#stage .bar {visibility:hidden !important}")
    # Require contrast across the upper body, away from the permanently
    # visible garment. A clear canvas or the backdrop alone must fail.
    with Image.open(BytesIO(image)) as frame:
        w, h = frame.size
        chest = frame.crop((w // 3, h // 6, 2 * w // 3, 2 * h // 5)).convert("L")
        lo, hi = chest.getextrema()
        assert hi - lo > 40 and sum(chest.histogram()[:hi - 25]) > 1000, (lo, hi)
    return image


def selected(page):
    return page.locator("#layers label:has(small) input:checked").evaluate_all(
        "els => els.reduce((bits, e) => bits | Number(e.value), 0)")


class Audit:
    def __init__(self, page, url, entry):
        self.page = page
        self.requests, self.errors = [], []
        self.total = 0
        page.set_default_timeout(90_000)
        page.on("pageerror", lambda e: self.errors.append(str(e)))
        page.on("request", lambda request: self.requests.append(request))
        page.route("**/*", lambda r: r.continue_() if r.request.url.startswith(url) else r.abort())
        page.goto(url + "#" + entry, wait_until="networkidle")
        verify_gate(page, self.paths())
        self.requests.clear()
        page.evaluate(PROBE)
        page.check("#age")
        with page.expect_response("**" + MANIFEST) as manifest:
            page.click("#continue")
        doc = manifest.value.json()
        self.inventory = doc["inventory"]
        self.chunks = {}
        for i, chunk in enumerate(doc["chunks"]):
            layer, = {draw["layer"] for draw in chunk["pages"]}
            self.chunks[f"/local/bake/full-{i:03}.bin"] = (layer, chunk["bytes"])
        wait_for_design(page, "")
        assert page.input_value("#detail") == "full"
        counts = {key: page.text_content("#" + key) for key in FULL}
        assert counts == FULL, counts
        assert page.locator("#layers label:has(small) input").count() == 26
        mask = ALL if entry == "assembly" else SKIN
        files = {MANIFEST, EDIT} | self.files(mask)
        if mask == SKIN:
            assert len(files) == 3 and self.files(mask) == self.files(1 << 22)
            files.add(EYES)
        self.first = self.frame("#" + entry, mask, files)
        assert self.first.gpu == self.first.bound, (entry, self.first.gpu, self.first.bound)
        self.initial_bytes = self.total

    def paths(self):
        return [urlsplit(r.url).path for r in self.requests]

    def files(self, mask):
        # Generated Foot, Hand and Thorax contribute GPU bytes but no requests.
        return {path for path, (layer, _) in self.chunks.items()
                if mask & (1 << layer) and layer not in GENERATED_BITS}

    def static_bytes(self, mask):
        return sum(size for layer, size in self.chunks.values() if mask & (1 << layer))

    def triangles(self, mask):
        # The protected rest view shows every selected page at full scale.
        # The optical subset is omitted when the full T07 layer includes it.
        layers = self.inventory["layers"]
        count = sum(row["triangles"] for i, row in enumerate(layers) if mask & (1 << i))
        if mask & (1 << 25):
            count += 2 * (self.inventory["points"] - self.inventory["strands"])
        if mask & (1 << 21) and not mask & (1 << 17):
            count += EYE_TRIANGLES
        return count + GARMENT_TRIANGLES

    def frame(self, stage, mask, files=(), *, rejected=False):
        page = self.page
        page.wait_for_selector("#layerPanel[aria-busy]", state="detached")
        image = picture(page)
        status = page.text_content("#layerStatus").strip()
        assert (status.startswith("Layers unchanged.") if rejected else not status), (stage, status)
        assert page.get_attribute("#studio", "data-layer-mask") == str(mask), (stage, status)
        assert selected(page) == mask and page.text_content("#visible") == f"{mask.bit_count()} / 26 visible"
        assert page.text_content("#privacyStatus") == "Boxer briefs"
        for name, expected in PRESETS.items():
            assert page.get_attribute("#" + name, "aria-pressed") == str(mask == expected).lower(), name
        paths = self.paths()
        assert Counter(paths) == Counter(files), (stage, paths, sorted(files))
        sizes = {path: body_size(r) for path, r in zip(paths, self.requests, strict=True)}
        self.requests.clear()
        self.total += sum(sizes.values())
        stats = page.evaluate("window.lazyAudit")
        assert stats["devices"] == 1 and not stats["errors"] and not self.errors, (stats, self.errors)
        gpu = int(page.get_attribute("#studio", "data-gpu-bytes"))
        triangles = self.triangles(mask)
        assert stats["indices"] == 3 * triangles, (stage, triangles, stats)
        assert gpu >= stats["boundBytes"] > 0, (stage, gpu, stats)
        print(json.dumps(dict(stage=stage, mask=mask, files=sizes, modelBytes=sum(sizes.values()),
                              cumulativeModelBytes=self.total, gpuBytes=gpu,
                              boundBytes=stats["boundBytes"], drawnTriangles=triangles)), flush=True)
        return Frame(gpu, stats["boundBytes"], image)


def toggle(page, mask):
    page.click(f'#layers input[value="{mask}"]')


def exercise(audit):
    page, original = audit.page, audit.first
    change_fat(page, 32)
    fat = audit.frame("fat/32", SKIN, ["/local/fat/32.bin"])
    fat.changed_from(original)
    assert (fat.gpu, fat.bound) == (original.gpu, original.bound)
    page.click("label[for=viewLayers]")
    toggle(page, ADIPOSE)
    both = audit.frame("show adipose", SKIN | ADIPOSE)
    extra = both.gpu - fat.gpu
    assert extra == both.bound - fat.bound and extra > 0
    toggle(page, SKIN)
    shell = audit.frame("adipose at 32", ADIPOSE)
    shell.changed_from(fat)
    page.click("label[for=viewSimulation]")
    change_fat(page, 12)
    lean = audit.frame("adipose at 12", ADIPOSE)
    lean.changed_from(shell)
    page.click("label[for=viewLayers]")
    page.click("#skin")
    verify_replay(original.image, audit.frame("skin", SKIN).image)
    # An edit with T02 hidden should release its stale buffers. No additional
    # internal layer or composition is requested when restoring rest.
    page.click("label[for=viewSimulation]")
    change_fat(page, 32)
    again = audit.frame("fat/32 hidden adipose", SKIN, ["/local/fat/32.bin"])
    assert again.gpu == fat.gpu
    verify_replay(fat.image, again.image)
    change_fat(page, 12)
    previous = audit.frame("rest", SKIN)
    verify_replay(original.image, previous.image)
    page.click("label[for=viewLayers]")
    resident = SKIN
    for name in ("skeleton", "muscles", "organs", "all"):
        page.click("#" + name)
        mask = PRESETS[name]
        new = mask & ~resident
        current = audit.frame(name, mask, audit.files(new))
        current.changed_from(previous)
        expected = previous.gpu + audit.static_bytes(new) + (extra if new & ADIPOSE else 0)
        assert current.gpu == expected, (name, expected, current.gpu)
        page.click("#" + name)
        repeated = audit.frame(name + " again", mask)
        assert current.gpu == repeated.gpu
        verify_replay(current.image, repeated.image)
        resident |= mask
        previous = current
    page.click("#skin")
    restored = audit.frame("return to exterior", SKIN)
    verify_replay(original.image, restored.image)
    assert restored.gpu == previous.gpu
    return previous


def recovery(audit):
    page, original = audit.page, audit.first
    page.click("label[for=viewLayers]")

    def hold(bit):
        path, = audit.files(bit)
        pending = []
        page.route("**" + path, lambda r: pending.append(r), times=1)
        with page.expect_request("**" + path):
            toggle(page, bit)
        page.wait_for_selector('#layerPanel[aria-busy="true"]')
        assert page.text_content("#layerStatus").startswith("Loading")
        assert selected(page) == SKIN | bit
        assert page.get_attribute("#studio", "data-layer-mask") == str(SKIN)
        assert audit.paths() == [path]
        audit.requests.clear()  # Omit the injected response from transfer measurements.
        return path, pending[0]

    fascia = 1 << 20
    path, pending = hold(fascia)
    verify_replay(original.image, picture(page))
    page.click("#skin")
    page.wait_for_function("p => lazyAudit.aborted.includes(p)", arg=path)
    pending.abort()
    cancelled = audit.frame("cancelled", SKIN)
    assert cancelled.gpu == original.gpu
    verify_replay(original.image, cancelled.image)
    path, pending = hold(fascia)
    pending.fulfill(body=b"truncated")
    rejected = audit.frame("damaged response", SKIN, rejected=True)
    assert rejected.gpu == original.gpu
    verify_replay(original.image, rejected.image)
    toggle(page, fascia)
    retried = audit.frame("retry", SKIN | fascia, [path])
    assert retried.gpu == original.gpu + audit.static_bytes(fascia)
    page.click("#skin")
    audit.frame("before lock", SKIN)
    _, pending = hold(1 << 11)
    with page.expect_navigation(wait_until="networkidle"):
        page.click("#lock")
    pending.abort()
    verify_gate(page, audit.paths())
    assert not page.locator("#layers input").count() and not audit.errors, audit.errors


def run(browser, url):
    def fresh(entry):
        page = browser.new_page(viewport={"width": 1536, "height": 980}, service_workers="block")
        return Audit(page, url, entry)

    lazy = fresh("reference")
    complete = exercise(lazy)
    lazy.page.close()
    eager = fresh("assembly")
    verify_replay(complete.image, eager.first.image)
    assert complete.gpu == eager.first.gpu + EYE_BYTES and complete.bound == eager.first.bound
    eager.page.click("label[for=viewLayers]")
    eager.page.click("#skin")
    skin = eager.frame("assembly to exterior", SKIN, [EYES])
    verify_replay(lazy.first.image, skin.image)
    eager.page.close()
    interrupted = fresh("reference")
    recovery(interrupted)
    interrupted.page.close()
    print("Cold exterior savings over cold assembly", eager.first.gpu - lazy.first.gpu,
          "GPU geometry bytes,", eager.initial_bytes - lazy.initial_bytes, "model response bytes")
    print("On-demand layer checks passed.", flush=True)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run without -O to keep browser assertions enabled")
    args = browser_parser(__doc__).parse_args()
    with studio_url(args.url) as url, sync_playwright() as pw:
        browser = pw.chromium.launch(channel=args.channel, headless=True)
        try:
            print(args.channel, browser.version, url, flush=True)
            run(browser, url)
        finally:
            browser.close()
