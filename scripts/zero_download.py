"""Verify a fresh Full studio offline after the shell. --measure profiles the online baseline.

Counts encoded HTTP response bodies, excluding headers. The shell checks flag known
tables, common embedded payloads and size regressions. They cannot prove that all
possible encodings of model data are absent. Inspect changes to the generator too.
"""
import csv
import hashlib
import json
import re
import zlib
from collections import Counter
from pathlib import Path
from urllib.parse import urlsplit

from layer_crosswalk import PRESETS, require

ROOT = Path(__file__).resolve().parents[1]
WASM = "/pkg/human_host_bg.wasm"
# Compare decoded sizes too, so HTTP compression cannot hide large payloads.
# The initial release shell uses ~1.45 MB of WASM, including ~241 KB of data.
SHELL = {
    "/": ("text/html", 32 * 1024),
    "/assembly.css": ("text/css", 32 * 1024),
    "/export.css": ("text/css", 8 * 1024),
    "/assembly.js": ("text/javascript", 8 * 1024),
    "/pkg/human_host.js": ("text/javascript", 160 * 1024),
    WASM: ("application/wasm", 2 * 1024 * 1024),
}
RIG = "research/reference/PSN511-motion/checks/nodes.csv"
TABLES = (RIG, "research/hair.csv", "crates/assembly/src/states.json")
MANIFEST = "/local/bake/full.json"
EDIT = "/local/bake/edit.bin"
BEARD = "/local/beard/guides.bin"
EYES = "/local/bake/eyes.bin"
DETAIL = "/local/bake/detail.bin"
EXTERIOR = "/local/bake/exterior.bin"
ADIPOSE = "/local/bake/adipose.bin"
# Both audit seeds (838865 and export's 334) open at 14% fat.
EXTERIOR_14 = "/local/bake/exterior-14.bin"
ADIPOSE_14 = "/local/bake/adipose-14.bin"
FAT_14 = "/local/fat/14.bin"
GENERATED_BITS = {4: "Foot", 5: "Hand", 24: "Thorax"}
BONE_BITS = {**GENERATED_BITS, 0: "Arm and forearm", 2: "Dentition", 6: "Hyoid bone", 9: "Shoulder girdle"}
SPINE_BITS = {**BONE_BITS, 10: "Spine"}
CHUNK = re.compile(r"/local/bake/full-[0-9]{3}\.bin")
FAT = re.compile(r"/local/fat/(?:1[3-9]|2[0-9]|3[0-2])\.bin")
FULL = {"meshes": "2,164", "vertices": "12,471,853", "triangles": "24,886,457",
        "resolution": "457 / 457"}


def exterior_files(generated, split):
    files = {MANIFEST, EYES, "/local/bake/full-037.bin"}
    files.update((EXTERIOR, EXTERIOR_14) if split else (EDIT, FAT_14))
    if not generated:
        files.add(BEARD)
    return files


def allowed(base, url, method, phase, measure, split=False):
    parts = urlsplit(url)
    path = parts.path
    if method != "GET" or url != base.rstrip("/") + path:
        return False
    if phase == "shell":
        return path in SHELL or path == "/portraits.webp"
    if split:
        if not measure:
            return False
        if phase == "startup":
            return path == DETAIL or path in exterior_files(True, True)
        if phase == "assembly":
            return path in (ADIPOSE, ADIPOSE_14) or bool(CHUNK.fullmatch(path))
        # This audit edits with T02 visible. Both surfaces use the full recipe.
        return phase == "interaction" and bool(FAT.fullmatch(path))
    if phase == "assembly":
        return bool(measure and CHUNK.fullmatch(path))
    if path == EYES:
        return measure and phase == "startup"
    return bool(measure and phase in ("startup", "interaction")
                and (path in (MANIFEST, EDIT, BEARD) or CHUNK.fullmatch(path) or FAT.fullmatch(path)))


def u32(data, offset):
    value = 0
    for shift in range(0, 35, 7):
        require(offset < len(data), "Truncated WASM length")
        byte = data[offset]
        offset += 1
        value |= (byte & 127) << shift
        if byte < 128:
            require(value < 2**32, "Invalid WASM length")
            return value, offset
    raise ValueError("Invalid WASM length")


def wasm_sections(data):
    require(data[:8] == b"\0asm\1\0\0\0", "Invalid WASM header")
    sizes = Counter()
    pos = 8
    while pos < len(data):
        kind = data[pos]
        length, start = u32(data, pos + 1)
        pos = start + length
        require(pos <= len(data), "Truncated WASM section")
        if kind == 0:
            n, name = u32(data, start)
            require(name + n <= pos, "Truncated WASM custom section")
            require(data[name:name+n] in (b"name", b"producers", b"target_features"),
                    "Unexpected WASM custom section")
        sizes[kind] += length
    require(sizes[10] > 0, "Missing WASM code")
    require(sizes[11] <= 320 * 1024, "Oversized WASM data sections")
    require(sizes[0] <= 384 * 1024, "Oversized WASM custom sections")
    return {"code": sizes[10], "data": sizes[11], "custom": sizes[0]}


def inspect_file(path, body):
    if path == "/portraits.webp":
        require(30 < len(body) <= 65536 and body[:4] == b"RIFF" and body[8:16] == b"WEBPVP8 "
                and int.from_bytes(body[4:8], "little") == len(body)-8
                and body[23:26] == b"\x9d\x01\x2a"
                and int.from_bytes(body[26:28], "little") == 1680
                and int.from_bytes(body[28:30], "little") == 150, "Invalid preset preview strip")
        return {}
    require(0 < len(body) <= SHELL[path][1], "Unexpected decoded file size")
    if path == WASM:
        # Flag large, incompressible spans even when they lack a known file signature.
        window = 32 * 1024
        for start in range(0, len(body) - window + 1, window // 2):
            require(len(zlib.compress(body[start:start+window], 1)) < window * 0.95,
                    "Large opaque WASM payload")
    else:
        body.decode("utf-8")
        require(b"\0" not in body, "Binary content in a text file")
        require(not re.search(rb"(?:\bdata:[^,\s]{0,128},[^\s'\"()]{8,}|"
                              rb"(?:\s*(?:0x[\da-f]+|[-.\d]+)\s*,){256}|"
                              rb"(?:\\x[\da-f]{2}|\\u[\da-f]{4}){64})", body, re.I),
                "Embedded payload in a text file")
    require(not re.search(rb"[A-Za-z0-9+/_=-]{2048,}|HGPCAP01|HGPMES0[12]|HGPRCP01|PK\x03\x04", body),
            "Embedded encoded data or model frame")
    return wasm_sections(body) if path == WASM else {}


def exported_axes(source):
    rows = csv.reader(source.decode("utf-8").splitlines())
    return "".join(",".join(row[:3] + row[4:10]) + "\n" for row in rows).encode()


def check_generated_tables(files):
    """The GLB and neutral pose must share the same rig in the measured build."""
    allowed = len(exported_axes((ROOT / RIG).read_bytes()))
    total = sum(sum(file.get("embeddedTables", {}).values()) for file in files.values())
    require(total <= allowed, "Extra embedded model data in the generated application")
    require(all(name == RIG for file in files.values() for name in file.get("embeddedTables", {})),
            "Unexpected embedded source table in the generated application")


def embedded_tables(body):
    hits = {}
    for name in TABLES:
        source = (ROOT / name).read_bytes().replace(b"\r\n", b"\n")
        tables = {source}
        if name == RIG:
            # The offline GLB export retains the hierarchy and coordinates
            # in plain CSV. Attribute those bytes to the original rig too.
            tables.add(exported_axes(source))
        count = sum(body.count(data) * len(data) for table in tables
                    for data in {table, table.replace(b"\n", b"\r\n")})
        if count:
            hits[name] = count
    return hits


def dependencies(manifest, sizes, generated=False, split=False):
    """Attribute each compressed file once, keeping shared recipes separate."""
    require(manifest["lod"] == "full", "Wrong detail manifest")
    layers = [{"name": " ".join(row["name"].split()), "files": [], "bytes": 0}
              for row in manifest["inventory"]["layers"]]
    expected = {"spine": SPINE_BITS, "bones": BONE_BITS}.get(generated, GENERATED_BITS)
    seen, generated_bits = set(), set()
    for i, chunk in enumerate(manifest["chunks"]):
        path = f"/local/bake/full-{i:03}.bin"
        ids = {page["layer"] for page in chunk["pages"]}
        require(len(ids) == 1, f"Cannot assign a mixed or empty chunk to one layer {path}")
        bit = ids.pop()
        require(0 <= bit < len(layers), f"Invalid layer in {path}")
        if generated and bit in expected:
            require(layers[bit]["name"] == expected[bit], f"Unexpected generated layer {bit}")
            require(path not in sizes, f"Generated layer requested {path}")
            layers[bit].setdefault("omittedFiles", []).append(path)
            generated_bits.add(bit)
            continue
        require(sizes.get(path, 0) > 0, f"Missing response for {path}")
        layers[bit]["files"].append(path)
        layers[bit]["bytes"] += sizes[path]
        seen.add(path)
    require(seen == {p for p in sizes if CHUNK.fullmatch(p)}, "Unlisted Full chunk")
    if DETAIL in sizes:
        require(split and len(layers) > 19 and layers[19]["name"].startswith("T09 "), "Missing skin detail target")
        layers[19]["files"].append(DETAIL)
        layers[19]["bytes"] += sizes[DETAIL]
        seen.add(DETAIL)
    if EYES in sizes:
        require(len(layers) > 17 and layers[17]["name"].startswith("T07 "), "Missing T07 eye source")
        layers[17]["files"].append(EYES)
        layers[17]["bytes"] += sizes[EYES]
        seen.add(EYES)
    if generated:
        require(generated_bits == expected.keys(), "Missing generated layer in manifest")
        if generated == "spine":
            require(len(layers[10]["omittedFiles"]) == 2, "Expected both generated spinal chunks")
        require(BEARD not in sizes, "Generated groom requested the beard pack")
        if not split:
            require({MANIFEST, EDIT, FAT_14} <= sizes.keys(), "Missing generated studio input")
    if split:
        required = {MANIFEST, EYES, EXTERIOR, EXTERIOR_14, ADIPOSE, ADIPOSE_14}
        require(generated and required <= sizes.keys(), "Missing split studio input")
        require(EDIT not in sizes and not any(FAT.fullmatch(p) for p in sizes), "Unexpected combined recipe")
        require(len(layers) > 12 and layers[12]["name"].startswith("T02 "), "Missing T02 adipose layer")
        for path in (ADIPOSE, ADIPOSE_14):
            layers[12]["files"].append(path)
            layers[12]["bytes"] += sizes[path]
            seen.add(path)
    else:
        require(not {EXTERIOR, EXTERIOR_14, ADIPOSE, ADIPOSE_14} & sizes.keys(), "Unexpected split recipe")
    shared = {p: n for p, n in sizes.items() if p not in seen}
    layers.append({"name": "Hair", "files": [], "bytes": 0})
    for bit, layer in enumerate(layers):
        layer["bit"] = bit
        if not layer["files"] and bit not in generated_bits:
            layer["shared"] = [p for p in shared if p in (EDIT, EXTERIOR, EXTERIOR_14) or FAT.fullmatch(p)
                               or (layer["name"] == "Hair" and p == BEARD)]
    return {"layers": layers, "sharedBytesByFile": shared}


class Traffic:
    def __init__(self, base, measure, generated=False, split=False):
        self.base = base
        self.measure = measure
        self.generated = generated
        self.split = split
        self.phase = "shell"
        self.requests = []
        self.errors = []

    def observe(self, request):
        self.requests.append((self.phase, request))
        if not allowed(self.base, request.url, request.method, self.phase, self.measure, self.split):
            self.errors.append(f"Unexpected {self.phase} request {request.method} {request.url[:160]}")

    def route(self, route):
        request = route.request
        if allowed(self.base, request.url, request.method, self.phase, self.measure, self.split):
            route.continue_()
        else:
            route.abort("blockedbyclient")

    def shell(self, report):
        files = {}
        allowed_shell = {**SHELL, "/portraits.webp": ("image/webp", 65536)}
        for phase, request in self.requests:
            path = urlsplit(request.url).path
            require(phase == "shell" and path in allowed_shell and path not in files, f"Unexpected shell request {path}")
            response = request.response()
            require(response and response.ok and not response.from_service_worker, f"Failed shell request {path}")
            mime = response.headers["content-type"].split(";")[0]
            require(mime == allowed_shell[path][0], f"Unexpected content type {path}")
            data = response.body()
            files[path] = {"bytes": body_size(request), "decodedBytes": len(data),
                           "sha256": hashlib.sha256(data).hexdigest()}
            tables = embedded_tables(data)
            if tables:
                files[path]["embeddedTables"] = tables
                if not self.measure:
                    self.errors.append(f"Embedded source tables in {path} {list(tables)}")
            files[path].update(inspect_file(path, data))
        require(files.keys() >= SHELL.keys(), "Incomplete application shell")
        report["appFiles"] = files
        report["appBytes"] = sum(file["bytes"] for file in files.values())
        report["embeddedTableBytesWithinApp"] = sum(sum(file.get("embeddedTables", {}).values())
                                                    for file in files.values())
        if self.generated:
            check_generated_tables(files)

    def summarize(self, report):
        startup, assembly, edits = Counter(), Counter(), Counter()
        phases = {"startup": startup, "assembly": assembly, "interaction": edits}
        manifest = None
        for phase, request in self.requests:
            if phase == "shell":
                continue
            path = urlsplit(request.url).path
            if not self.measure:
                report.setdefault("attemptedAfterShell", []).append(path[:160])
                continue
            require(phase in phases, f"Unexpected model request in {phase}")
            if phase != "interaction":
                require(path not in phases[phase], f"Repeated {phase} file {path}")
            phases[phase][path] += body_size(request)
            if path == MANIFEST:
                manifest = request.response().json()
        full = startup + assembly
        report.update(initialModelBytes=startup.total(), initialTotalBytes=report["appBytes"] + startup.total(),
                      deferredModelBytes=assembly.total(), fullModelBytes=full.total(),
                      editModelBytes=edits.total(), requestsAfterShell=sum(p != "shell" for p, _ in self.requests),
                      editBytesByFile=dict(edits), modelBytes=full.total() + edits.total(),
                      totalResponseBytes=report["appBytes"] + full.total() + edits.total())
        if self.generated:
            require(startup and all(FAT.fullmatch(p) for p in edits),
                    "Generated profile requires the Full manifest and composition-only edits")
        if self.split:
            require({p for p in assembly if not CHUNK.fullmatch(p)} == {ADIPOSE, ADIPOSE_14},
                    "Expected both T02 files only on the first full reveal")
            require(edits.keys() == {"/local/fat/31.bin", FAT_14}, "Expected full recipes with T02 visible")
        if full:
            require(manifest is not None, "Missing Full manifest for layer attribution")
            exterior = exterior_files(self.generated, self.split)
            if self.split and DETAIL in startup:
                exterior.add(DETAIL)
            require(startup.keys() == exterior, "Unexpected initial exterior files")
            require(not startup.keys() & assembly.keys(), "Repeated initial file for Full assembly")
            report.update(dependencies(manifest, full, self.generated, self.split))


def body_size(request):
    response = request.response()
    require(response and response.status == 200 and not response.from_service_worker,
            f"Failed response {request.url}")
    size = request.sizes()["responseBodySize"]
    require(size > 0 and int(response.headers.get("content-length", size)) == size,
            f"Unverified response size {request.url}")
    return size


def exercise(page, traffic, report):
    from studio_browser import (
        change_fat,
        frame_difference,
        verify_startup,
        wait_for_design,
        wait_for_frame,
        wait_for_preset,
    )

    page.set_default_timeout(90_000)
    # Pause just after WASM loads to establish the offline boundary before
    # the editor requests its first model byte.
    page.add_init_script("""(() => {
        let resume;
        const ready = new Promise(resolve => { resume = resolve; });
        for (const name of ['instantiate', 'instantiateStreaming']) {
            const load = WebAssembly[name];
            if (!load) continue;
            WebAssembly[name] = async function(...args) {
                const wasm = await load.apply(this, args);
                window.resumeStudio = resume;
                await ready;
                return wasm;
            };
        }
        window.probe = {draws: 0, indices: 0};
        const acquire = GPUCanvasContext.prototype.getCurrentTexture;
        GPUCanvasContext.prototype.getCurrentTexture = function(...args) {
            probe.draws = probe.indices = 0;
            return acquire.apply(this, args);
        };
        const original = GPURenderPassEncoder.prototype.drawIndexed;
        GPURenderPassEncoder.prototype.drawIndexed = function(...args) {
            probe.draws++;
            probe.indices += args[0] * (args[1] ?? 1);
            return original.apply(this, args);
        };
    })()""")
    page.goto(traffic.base + "#seed=838865", wait_until="commit")
    page.wait_for_function("() => !!window.resumeStudio")
    verify_startup(page, [urlsplit(r.url).path for _, r in traffic.requests])
    traffic.shell(report)
    if not traffic.measure:
        page.context.set_offline(True)
        require(not page.evaluate("navigator.onLine"), "Browser remained online")
    traffic.phase = "startup"
    page.evaluate("() => {probe.start = performance.now(); window.resumeStudio() }")
    wait_for_design(page, "fat/14")
    wait_for_preset(page, "skin")

    def drawing():
        return page.evaluate("""() => ({draws: probe.draws, triangles: probe.indices / 3,
            startupToReadyMs: Math.round(performance.now() - probe.start)})""")

    exterior = drawing()
    require(exterior["triangles"] >= 268_845 + 12_096 + 49_152, f"Incomplete exterior drawing {exterior}")
    report["initialDraw"] = exterior
    traffic.phase = "assembly"
    page.click("label[for=viewLayers]")
    page.click("#all")
    wait_for_preset(page, "all")
    draw = drawing()
    require(draw["triangles"] >= 24_886_457, f"Incomplete Full drawing {draw}")
    report["fullDraw"] = draw
    traffic.phase = "interaction"
    require(page.input_value("#seed") == "838865", "Wrong seed")
    require(page.input_value("#detail") == "full", "Wrong detail")
    counts = {key: page.text_content("#" + key) for key in FULL}
    require(counts == FULL, f"Unexpected model counts {counts}")
    report["inventory"] = counts
    layers = page.locator("#layers label:has(small) input")
    require(layers.count() == 26, "Incomplete layer controls")

    def frame():
        wait_for_frame(page)
        return page.locator("#viewport").screenshot()

    def changed(before, name):
        after = frame()
        maximum, channels = frame_difference(before, after)
        require(maximum > 10 and channels > 1000, f"Viewport did not change during {name}")
        return after

    initial = frame()
    page.select_option("#focus", "head")
    head = changed(initial, "head focus")
    page.click("#side")
    changed(head, "camera rotation")
    page.click("#reset")
    previous = frame()
    for name, mask in PRESETS.items():
        page.click("#" + name)
        wait_for_preset(page, name)
        selected = layers.evaluate_all("els => els.reduce((m,e) => e.checked ? m | Number(e.value) : m, 0)")
        require(selected == mask, f"Wrong visibility mask {name}")
        if name != "all":
            previous = changed(previous, name)
    page.click("#all")
    wait_for_preset(page, "all")
    page.click("label[for=viewSimulation]")
    before_edit = frame()
    change_fat(page, 31)
    edited = changed(before_edit, "composition change")
    change_fat(page, 14)
    restored = changed(edited, "composition restore")
    # A manual edit can also clamp grooming settings. Report replay differences
    # separately from the two required composition changes.
    maximum, channels = frame_difference(before_edit, restored)
    report["editReplay"] = {"maxChannelDelta": maximum, "changedChannels": channels}
    if not traffic.measure:
        require(not page.evaluate("navigator.onLine"), "Browser left offline mode")
    require(page.input_value("#detail") == "full" and page.get_attribute("#all", "aria-pressed") == "true",
            "Full view was not restored")
    report["interactions"] = ["head", "side", *PRESETS, "fat/31", "fat/14"]


def run(browser, url, measure, generated=False, split=False):
    context = browser.new_context(viewport={"width": 1536, "height": 980}, service_workers="block")
    traffic = Traffic(url, measure, generated, split)
    context.on("request", traffic.observe)
    context.route("**/*", traffic.route)
    context.route_web_socket("**/*", lambda ws: traffic.errors.append("Unexpected WebSocket"))
    page = context.new_page()
    page.on("pageerror", lambda error: traffic.errors.append(str(error)))
    session = context.new_cdp_session(page)
    session.send("Network.enable")
    session.send("Network.setCacheDisabled", {"cacheDisabled": True})
    session.on("Network.requestServedFromCache", lambda _: traffic.errors.append("Cache hit"))

    def check_in_memory(event):
        # These schemes need not reach Playwright's HTTP routing hooks.
        target = event["request"]["url"]
        if target.startswith(("blob:", "data:")) and target != "data:,":
            traffic.errors.append("Unexpected blob or data URL")

    session.on("Network.requestWillBeSent", check_in_memory)
    report = {"mode": "measure" if measure else "strict", "generated": generated, "split": split,
              "browser": browser.version, "seed": 838865}
    try:
        exercise(page, traffic, report)
    except Exception as error:
        traffic.errors.append(str(error) or type(error).__name__)
    try:
        if "appBytes" in report:
            traffic.summarize(report)
    except Exception as error:
        traffic.errors.append(str(error) or type(error).__name__)
    finally:
        context.close()
    report["errors"] = list(dict.fromkeys(traffic.errors))
    report["zeroDownloadVerified"] = not report["errors"] and not measure
    print(json.dumps(report, allow_nan=False), flush=True)
    return int(bool(report["errors"]))


def main():
    from playwright.sync_api import sync_playwright
    from studio_browser import browser_parser, studio_url

    require(__debug__, "Run without -O to retain browser assertions")
    parser = browser_parser(__doc__)
    parser.add_argument("--measure", action="store_true", help="Allow online baseline model requests for accounting")
    parser.add_argument("--split", action="store_true",
                        help="With --measure --generated, require separate exterior and deferred adipose recipes")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--generated-spine", dest="generated", action="store_const", const="spine",
                      help="With --measure, require the extended bone layers and both spinal chunks")
    mode.add_argument("--generated-bones", dest="generated", action="store_const", const="bones",
                      help="With --measure, require the extended set of source-generated bone layers")
    mode.add_argument("--generated", action="store_true",
                        help="With --measure, require generated Foot, Hand, Thorax and beard omissions")
    args = parser.parse_args()
    if args.generated and not args.measure:
        parser.error("Generated profiles require --measure")
    if args.split and not args.generated:
        parser.error("--split requires --measure and a generated profile")
    with studio_url(args.url) as url, sync_playwright() as pw:
        browser = pw.chromium.launch(channel=args.channel, headless=True)
        try:
            return run(browser, url, args.measure, args.generated, args.split)
        finally:
            browser.close()


if __name__ == "__main__":
    raise SystemExit(main())
