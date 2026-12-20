"""Check the source lighting and framing. Optionally inspect local Cycles renders."""
import json
import math
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent


def check(folder=None):
    lights = json.loads((HERE / "lights.json").read_bytes())
    if set(lights) != {"Earth bounce", "Key", "Fill", "Left edge", "Silver rim"}:
        raise ValueError("Lighting rig changed")
    for name, light in lights.items():
        if light["type"] != "AREA" or light["shape"] != "DISK":
            raise ValueError(name)
        if not math.isclose(math.hypot(*light["axis"]), 1.0, abs_tol=1e-5):
            raise ValueError(f"{name} axis is not normalized")
        if light["energy"] <= 0 or light["size_mm"] <= 0:
            raise ValueError(name)
    if folder is None:
        print("Lighting record consistent. No image comparison.")
        return
    from PIL import Image
    if lights != json.loads((folder / "lights.json").read_bytes()):
        raise ValueError("Lighting changed")
    for label in ("body", "head"):
        with Image.open(folder / f"cycles-{label}.png") as image:
            if image.size != (1100, 1200) or image.mode != "RGB":
                raise ValueError("Unexpected framing or format")
            if label == "body":
                # Guard projects to x 401.5..698.5, y 460.4..804.9.
                # Exclude antialiasing at the four outer edges.
                r, g, b = image.crop((406, 466, 694, 797)).getextrema()
                if r[1] > 45 or not 90 < g[0] <= g[1] < 145 or b[0] < 195:
                    raise ValueError("Opaque guard colour changed")
            print(label, image.size, image.mode)


if __name__ == "__main__":
    check(*(Path(arg) for arg in sys.argv[1:]))
