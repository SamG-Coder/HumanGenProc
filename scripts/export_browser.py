"""Exercise protected studio downloads and detail changes in a temporary Edge profile."""
from collections import Counter
import csv
import json
import struct
import threading
from urllib.parse import urlsplit

from PIL import Image
from playwright.sync_api import sync_playwright
from serve import server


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
    assert page.is_disabled("#continue") and page.is_hidden("#studio")
    assert page.is_hidden("#exportMenu")
    assert not any(path.startswith(("/local/", "/pkg/")) for path in gets), gets
    assert page.request.get(url + "local/manifest.json").status == 403
    page.check("#age")
    page.click("#continue")

    def ready(detail, vertices, triangles):
        page.wait_for_function("""() => document.querySelector('#studio:not([hidden]):not([aria-busy])') !== null ||
            document.querySelector('#entryStatus').classList.contains('error')""")
        assert page.is_visible("#studio"), page.text_content("#entryStatus")
        assert page.input_value("#detail") == detail
        assert page.input_value("#state") == "fat/14"
        assert page.input_value("#seed") == "334"
        assert page.text_content("#vertices") == vertices
        assert page.text_content("#triangles") == triangles
        assert page.text_content("#meshes") == "2,164"
        assert not page.locator("#malePresets").count()
        assert not any(path.startswith("/local/presets/") for path in gets)
        assert not errors, errors
        print(detail, vertices, triangles, flush=True)

    ready("full", "12,471,853", "24,886,457")
    page.select_option("#detail", "viewport")
    ready("viewport", "6,730,790", "13,408,377")
    page.select_option("#detail", "full")
    ready("full", "12,471,853", "24,886,457")
    for path in ("/local/data.bin", "/local/quality_mesh/render.bin"):
        assert gets[path] == 1, gets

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
    page.reload(wait_until="networkidle")
    assert page.is_visible("#gate") and page.is_hidden("#studio")
    assert not page.is_checked("#age") and page.is_disabled("#continue")
    assert page.request.get(url + "local/manifest.json").status == 403
    assert not errors, errors
    print("Gate, detail cache and five studio downloads passed.")


if __name__ == "__main__":
    with server(0, True) as httpd, sync_playwright() as pw:
        threading.Thread(target=httpd.serve_forever, daemon=True).start()
        browser = pw.chromium.launch(channel="msedge", headless=True)
        try:
            exercise(browser.new_page(viewport={"width": 1536, "height": 980}),
                     f"http://127.0.0.1:{httpd.server_port}/")
        finally:
            browser.close()
            httpd.shutdown()
