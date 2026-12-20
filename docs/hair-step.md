# Regional body hair trim

The [Rust module](../crates/life/src/hair.rs) works on the original active guides for the 12 torso and limb regions, fine facial hair, both eyebrows and four eyelash regions. At frame 240 these contain 204,380 guides and 1,433,542 sampled positions. The three beard regions are empty at the saved amount. The scene provides no scalp guides.

The [region register](../research/hair.csv) describes the source pools and the [groom replay](../tools/groom/README.md) checks skin attachments and Blender controls. The new trim is a separate editing operation. The source Length control scales offsets, while trimming keeps each bend up to the cut. A short fibre remains untouched. The control specifies maximum arc length in millimetres along evaluated guide segments. It does not measure the distance from the skin normal or the length of a smoothed spline.

## Measured values

Each region's mean and maximum use the full [assembly export](../tools/assembly/README.md) from REST 240. For example, the chest preset has a nominal 16 mm length. Across 16,360 evaluated guides, including fine fibres, the mean is 8.220313 mm and the maximum is 34.411540 mm. The figures describe this character. They cannot establish population averages or growth rates.

Run this Python snippet from the repository root with the private pack and NumPy to reproduce the inputs. The six decimal places are a numerical comparison convention.

~~~python
import hashlib
import json
from pathlib import Path
import numpy as np

folder = Path(".local/assembly")
manifest = json.loads((folder / "manifest.json").read_bytes())
with (folder / "data.bin").open("rb") as stream:
    assert hashlib.file_digest(stream, "sha256").hexdigest() == manifest["data_sha256"]
    for region in manifest["hair"]:
        n, points = region["strands"], region["points"]
        if n == 0:
            continue
        stream.seek(region["offset"])
        xyz = np.fromfile(stream, "<f4", n * points * 3).reshape(n, points, 3)
        lengths = np.linalg.norm(np.diff(xyz.astype(float), axis=1), axis=2).sum(axis=1)
        print(region["name"], n, points, round(lengths.mean(), 6), round(lengths.max(), 6))
~~~

## Editing contract

Apply the limit to fresh evaluated positions for the current pose. The function consumes metres internally, validates the complete bank before changing it and preserves guide order. It linearly interpolates position and radius at the cut. Repeated tip samples retain the original stride. Ignore this padding for ribbon tangents and skip a fully collapsed guide. A zero limit shaves the region. Reset by reusing the unedited bank.

A local replay on all 19 active banks at a 3 mm limit shortened 67,479 guides. Every root stayed identical. The largest absolute error between the resulting length and the lesser of the input length and 3 mm was 0.000060 mm after float32 rounding. This checks geometry, with no claim about shader appearance or biological growth.
