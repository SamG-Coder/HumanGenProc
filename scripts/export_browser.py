"""Exercise protected studio downloads and detail changes in a temporary Edge profile."""
from collections import Counter
import csv
import json
import re
import struct
from urllib.parse import urlsplit

from PIL import Image
from studio_browser import browser_parser, run_browser, verify_gate, wait_for_design


def check_image(path, extension, angle):
    with Image.open(path) as image:
        assert image.format == extension.upper()
        assert image.size == (1100, 1200), image.size
        frame = image.convert("RGBA")
        # Offset the side swatch to avoid sampling the foreground fingers.
        x = 490 if angle == "side" else 540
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


def exercise(page, url):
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
    # Force a mismatch on the restored 59.7 MB editable body. The host
    # must stop before fixed geometry, even if the wire checksum passed.
    gets.clear()
    page.evaluate("""() => {
      const digest = SubtleCrypto.prototype.digest;
      SubtleCrypto.prototype.digest = function(algorithm, input) {
        if (input.byteLength === 59703130) {
          SubtleCrypto.prototype.digest = digest;
          return Promise.resolve(new ArrayBuffer(32));
        }
        return digest.call(this, algorithm, input);
      };
    }""")
    page.check("#age")
    page.click("#continue")
    page.wait_for_selector("#entryStatus.error")
    assert page.is_visible("#gate") and page.is_hidden("#studio") and page.is_hidden("#exportMenu")
    assert not page.is_checked("#age") and page.is_disabled("#continue")
    assert {path for path in gets if path.startswith("/local/")} == {
        "/local/bake/full.json", "/local/bake/edit.bin"
    }
    gets.clear()
    page.check("#age")
    page.click("#continue")

    common = {"/local/bake/edit.bin", "/local/beard/guides.bin", "/local/fat/14.bin"}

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
    for path in common | {"/local/bake/full.json"}:
        assert gets[path] == 1, (path, gets)
    full = {path for path in gets if path.startswith("/local/bake/full-")}
    assert full and all(gets[path] == 1 for path in full)
    assert not any(path.startswith("/local/bake/viewport") for path in gets)
    page.select_option("#detail", "viewport")
    ready("viewport", "6,730,790", "13,408,377")
    viewport = {path for path in gets if path.startswith("/local/bake/viewport-")}
    assert viewport and gets["/local/bake/viewport.json"] == 1
    assert all(gets[path] == 1 for path in full | viewport)
    page.select_option("#detail", "full")
    ready("full", "12,471,853", "24,886,457")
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
    with download("csv").open(encoding="utf-8", newline="") as stream:
        rows = list(csv.DictReader(stream))
    assert len(rows) == 26 and rows[-1]["layer"] == "Hair"
    for key, total in (("meshes", 2164), ("vertices", 12471853), ("triangles", 24886457),
                       ("regions", 22), ("strands", 204380), ("points", int(page.text_content("#points").replace(",", "")))):
        assert sum(int(row[key]) for row in rows) == total, key
    check_rig(download("glb").read_bytes())
    page.reload()
    ready("full", "12,471,853", "24,886,457")
    with page.expect_navigation():
        page.click("#lock")
    locked = {path: count for path, count in gets.items() if path.startswith("/local/")}
    page.reload(wait_until="networkidle")
    assert locked == {path: count for path, count in gets.items() if path.startswith("/local/")}
    assert page.is_visible("#gate") and page.is_hidden("#studio")
    assert not page.is_checked("#age") and page.is_disabled("#continue")
    assert page.request.get(url + "local/bake/full.json").status == 403
    assert not errors, errors
    print("Gate, baked levels of detail and five studio download formats passed.")


if __name__ == "__main__":
    run_browser(browser_parser(__doc__).parse_args(), exercise)
