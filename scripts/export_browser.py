"""Exercise protected studio downloads and detail changes in a temporary Edge profile."""
import csv
import json
import re
import struct
from collections import Counter
from urllib.parse import urlsplit

from layer_crosswalk import PRESETS
from PIL import Image
from studio_browser import (
    browser_parser,
    change_fat,
    run_browser,
    verify_gate,
    wait_for_design,
    wait_for_preset,
)
from zero_download import (
    ADIPOSE,
    ADIPOSE_14,
    BEARD,
    EDIT,
    EXTERIOR,
    EXTERIOR_14,
    EYES,
    FAT_14,
    GENERATED_BITS,
    MANIFEST,
    exterior_files,
)


def check_image(path, extension, angle):
    with Image.open(path) as image:
        assert image.format == extension.upper()
        assert image.size == (1100, 1200), image.size
        frame = image.convert("RGBA")
        # In profile the 20-pixel swatch sits between the sloping garment
        # edge and the foreground fingers, clear of both antialiased edges.
        x = 495 if angle == "side" else 540
        band = frame.crop((x, 642, x + 20, 656))
        pixels = band.load()
        for row in range(band.height):
            for col in range(band.width):
                r, _, b, a = pixels[col, row]
                assert a == 255 and r < 110 and b > r, (angle, extension, col, row, pixels[col, row])
        lo, hi = frame.convert("L").getextrema()
        assert hi - lo > 100, "Empty viewport"


def check_rig(data):
    magic, version, size, length, kind = struct.unpack_from("<4sIII4s", data)
    assert (magic, version, size, kind) == (b"glTF", 2, len(data), b"JSON")
    model = json.loads(data[20:20 + length])
    size, kind = struct.unpack_from("<I4s", data, 20 + length)
    assert kind == b"BIN\0" and size == len(data) - 28 - length == model["buffers"][0]["byteLength"]
    skin, = model["skins"]
    assert len(skin["joints"]) == 486
    mesh, = model["meshes"]
    primitive, = mesh["primitives"]
    assert primitive["mode"] == 1
    assert model["accessors"][primitive["attributes"]["POSITION"]]["count"] == 972


def exercise(page, url, generated=False, split=False):
    errors, gets = [], Counter()
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda r: gets.update([urlsplit(r.url).path]) if r.method == "GET" else None)
    page.set_default_timeout(90000)
    page.goto(url + "#seed=334", wait_until="networkidle")
    verify_gate(page, gets)
    assert page.is_hidden("#exportMenu")
    assert page.request.get(url + "local/bake/full.json").status == 403
    # Reject an incompatible manifest before requesting any geometry.
    page.route("**/local/bake/full.json", lambda route: route.fulfill(body=b"{}"), times=1)
    page.check("#age")
    page.click("#continue")
    page.wait_for_selector("#entryStatus.error")
    assert page.is_visible("#gate") and page.is_hidden("#studio") and page.is_hidden("#exportMenu")
    assert not page.is_checked("#age") and page.is_disabled("#continue")
    assert [path for path in gets if path.startswith("/local/")] == ["/local/bake/full.json"]
    # Force a mismatch on the reconstructed body, after its wire checksum
    # passes. No composition or fixed geometry should be requested yet.
    gets.clear()
    page.evaluate("""expected => {
      const digest = SubtleCrypto.prototype.digest;
      SubtleCrypto.prototype.digest = function(algorithm, input) {
        if (input.byteLength === expected) {
          window.rejectedBody = true;
          SubtleCrypto.prototype.digest = digest;
          return Promise.resolve(new ArrayBuffer(32));
        }
        return digest.call(this, algorithm, input);
      };
    }""", 14_828_094 if split else 59_703_130)
    page.check("#age")
    page.click("#continue")
    page.wait_for_selector("#entryStatus.error")
    assert page.evaluate("window.rejectedBody"), page.text_content("#entryStatus")
    assert page.is_visible("#gate") and page.is_hidden("#studio") and page.is_hidden("#exportMenu")
    assert not page.is_checked("#age") and page.is_disabled("#continue")
    assert {path for path in gets if path.startswith("/local/")} == {MANIFEST, EXTERIOR if split else EDIT}
    gets.clear()
    page.check("#age")
    with page.expect_response("**/local/bake/full.json") as first:
        page.click("#continue")

    common = {EDIT, EYES, FAT_14}
    deferred = {ADIPOSE, ADIPOSE_14} if split else set()
    if split:
        common.update({EXTERIOR, EXTERIOR_14} | deferred)
    if not generated:
        common.add(BEARD)

    def model_requests():
        return Counter({p: n for p, n in gets.items() if p.startswith("/local/")})

    def chunks(response, detail, count):
        manifest = response.value.json()
        assert manifest["lod"] == detail and len(manifest["chunks"]) == count
        expected, skipped = set(), set()
        for i, chunk in enumerate(manifest["chunks"]):
            layer, = {draw["layer"] for draw in chunk["pages"]}
            if generated and layer in GENERATED_BITS:
                skipped.add(layer)
            else:
                expected.add(f"/local/bake/{detail}-{i:03}.bin")
        if generated:
            assert skipped == GENERATED_BITS.keys()
        return expected

    def ready(detail, vertices, triangles):
        wait_for_design(page, "fat/14")
        assert page.input_value("#detail") == detail
        assert page.input_value("#seed") == "334"
        assert page.text_content("#vertices") == vertices
        assert page.text_content("#triangles") == triangles
        assert page.text_content("#meshes") == "2,164"
        assert not page.locator("#malePresets").count()
        for path in gets:
            if path.startswith("/local/") and path not in common:
                assert re.fullmatch(r"/local/bake/(?:full|viewport)(?:[.]json|-[0-9]{3}[.]bin)", path), path
        assert not errors, errors
        print(detail, vertices, triangles, flush=True)

    ready("full", "12,471,853", "24,886,457")
    wait_for_preset(page, "skin")
    # T12 is the only fixed layer in the exterior. The separate eye subset
    # provides visible globe parts without downloading the whole neural layer.
    exterior = exterior_files(generated, split)
    assert model_requests() == Counter(exterior), model_requests()
    full = chunks(first, "full", 40)
    page.click("label[for=viewLayers]")
    page.click("#all")
    wait_for_preset(page, "all")
    assert model_requests() == Counter(exterior | full | deferred), model_requests()
    assert not any(path.startswith("/local/bake/viewport") for path in gets)
    # With T02 already visible, both detail changes start from combined data.
    before = model_requests()
    with page.expect_response("**/local/bake/viewport.json") as second:
        page.select_option("#detail", "viewport")
    ready("viewport", "6,730,790", "13,408,377")
    wait_for_preset(page, "all")
    viewport = chunks(second, "viewport", 28)
    if split:
        assert model_requests() - before == Counter(viewport | {EDIT, FAT_14, "/local/bake/viewport.json"})
    assert {p for p in gets if p.startswith("/local/bake/viewport-")} == viewport
    assert viewport and gets["/local/bake/viewport.json"] == 1
    assert all(gets[path] == 1 for path in full | viewport)
    before = model_requests()
    page.select_option("#detail", "full")
    ready("full", "12,471,853", "24,886,457")
    wait_for_preset(page, "all")
    if split:
        assert model_requests() - before == Counter(full | {EDIT, FAT_14, MANIFEST})
    assert {p for p in gets if p.startswith("/local/bake/full-")} == full
    assert gets[EYES] == 1
    assert all(gets[path] <= 2 for path in full)
    assert all(gets[path] == 1 for path in viewport)

    def download(extension):
        page.click("#exportMenu > button")
        with page.expect_download(timeout=15000) as event:
            page.click(f'[data-format="{extension}"]')
        file = event.value
        assert file.suggested_filename.endswith("." + extension)
        assert not file.failure(), file.failure()
        print(file.suggested_filename, file.path().stat().st_size, flush=True)
        return file.path()

    page.click("#reset")
    for angle in ("side", "back", "front"):
        page.click("#" + angle)
        check_image(download("png"), "png", angle)
    check_image(download("webp"), "webp", "front")
    recipe = json.loads(download("json").read_bytes())
    assert (recipe["version"], recipe["seed"], recipe["state"], recipe["detail"]) == (1, 334, "fat/14", "full")
    assert recipe["view"]["focus"] == "full" and recipe["view"]["yaw"] == 0
    assert recipe["view"]["mask"] == PRESETS["all"]
    assert len(recipe["controls"]["appearance"]["face"]) == 8 and "motion" not in recipe
    with download("csv").open(encoding="utf-8", newline="") as stream:
        rows = list(csv.DictReader(stream))
    assert len(rows) == 26 and rows[-1]["layer"] == "Hair"
    for key, total in (("meshes", 2164), ("vertices", 12471853), ("triangles", 24886457),
                       ("regions", 22), ("strands", 204380), ("points", int(page.text_content("#points").replace(",", "")))):
        assert sum(int(row[key]) for row in rows) == total, key
    check_rig(download("glb").read_bytes())
    before = model_requests()
    page.reload()
    ready("full", "12,471,853", "24,886,457")
    wait_for_preset(page, "skin")
    assert model_requests() - before == Counter(exterior)
    assert gets[EYES] == 2
    if split:
        for level in (31, 14):
            before = model_requests()
            change_fat(page, level)
            wait_for_preset(page, "skin")
            assert model_requests() - before == Counter([f"/local/bake/exterior-{level}.bin"])
    with page.expect_navigation():
        page.click("#lock")
    locked = model_requests()
    page.reload(wait_until="networkidle")
    assert locked == model_requests()
    assert page.is_visible("#gate") and page.is_hidden("#studio")
    assert not page.is_checked("#age") and page.is_disabled("#continue")
    assert page.request.get(url + "local/bake/full.json").status == 403
    assert not errors, errors
    print("Gate, baked levels of detail and five studio download formats passed.")


if __name__ == "__main__":
    parser = browser_parser(__doc__)
    parser.add_argument("--generated", action="store_true", help="Require generated Foot, Hand, Thorax and beard")
    parser.add_argument("--split", action="store_true", help="With --generated, verify deferred adipose transfers")
    args = parser.parse_args()
    if args.split and not args.generated:
        parser.error("--split requires --generated")
    run_browser(args, exercise, args.generated, args.split)
