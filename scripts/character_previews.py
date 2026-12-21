"""Pack the ten private WebGPU front-view exports into the Studio preset strip."""
import argparse
import base64
from pathlib import Path

from playwright.sync_api import sync_playwright
from zero_download import inspect_file


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frames", type=Path, nargs=10, help="Head PNGs in preset order 01 to 10")
    parser.add_argument("--channel", default="msedge")
    args = parser.parse_args()
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel=args.channel)
        page = browser.new_page()
        page.set_content('<input type="file" multiple>')
        page.set_input_files("input", args.frames)
        data = page.locator("input").evaluate("""async input => {
            const canvas = document.createElement("canvas");
            canvas.width = 1680;
            canvas.height = 150;
            const ctx = canvas.getContext("2d", {alpha:false});
            ctx.imageSmoothingQuality = "high";
            for (const [i,file] of Array.from(input.files).entries()) {
                const image = await createImageBitmap(file);
                if (image.width !== 1100 || image.height !== 1200)
                    throw Error("Use full-resolution Studio viewport exports");
                ctx.drawImage(image, 46, 87, 1008, 900, i*168, 0, 168, 150);
                image.close();
            }
            return canvas.toDataURL("image/webp", .84).split(",")[1];
        }""")
        browser.close()
    strip = base64.b64decode(data, validate=True)
    # Keep the image chunk alone so shell accounting excludes optional browser metadata.
    if strip[12:16] == b"VP8X":
        offset = 12
        while offset + 8 <= len(strip) and strip[offset:offset+4] != b"VP8 ":
            size = int.from_bytes(strip[offset+4:offset+8], "little")
            offset += 8 + size + (size & 1)
        payload = b"WEBP" + strip[offset:]
        strip = b"RIFF" + len(payload).to_bytes(4, "little") + payload
    inspect_file("/portraits.webp", strip)
    output = Path(__file__).resolve().parents[1] / ".local/portraits.webp"
    output.parent.mkdir(exist_ok=True)
    output.write_bytes(strip)
    print(output, len(strip))


if __name__ == "__main__":
    main()
