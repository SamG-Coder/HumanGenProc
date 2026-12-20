# Height step 1

The [height module](../crates/life/src/height.rs) previews segment measurements under one uniform geometric scale, preserving the measured left and right differences. The source is the [frozen assembly](../tools/reference/README.md) in REST at frame 240 and 12% body fat. The outer skin spans 1733.392 mm from sole to scalp. This is an estimate of stature in the saved pose. Foot placement, head orientation, posture and elastic compression under load can change a standing measurement. Hair, helpers, internal tissue and the privacy overlay do not define either endpoint.

The [Health Survey for England 2024](https://digital.nhs.uk/data-and-information/publications/statistical/health-survey-for-england/2024/adults-overweight-and-obesity) reports mean male height of 175.8 cm in its height and weight section. This modern England survey supplies one optional comparison. It cannot establish medieval stature, ancestry, individual limb lengths or a valid slider range. The comparison uses a scale of 1758 / 1733.391848564148, approximately 1.014197.

| Armature span | Source mm | Projected at 1758 mm |
|---|---:|---:|
| Femur left | 425.975 | 432.023 |
| Femur right | 428.549 | 434.633 |
| Tibia left | 421.692 | 427.679 |
| Tibia right | 420.382 | 426.350 |

Each length is the Euclidean distance from head to tail of the corresponding [rig census](../tools/rig/README.md) bone. These are fitted motion axes. The [public nodes](../research/reference/PSN511-motion/checks/nodes.csv) reproduce all four lengths within 0.00005 mm, a numerical tolerance for comparing the two files. The lengths cannot substitute for maximum osteometric measurements. The module returns dimensions only and leaves mass, skin bindings, collisions, gait and growth unresolved.

## Recheck against the private model

Run the [assembly verifier](../tools/assembly/README.md) and [rig verifier](../tools/rig/README.md) first. The study data SHA-256 for data.bin is 6d736008c52b9eaea37b199f884558e391c7cff5d9291b943415e8ecc8b53895. The rig census digest is 33983c887652fda6879ae2ba79a58c662d8287fa2e8e174610f19bd1cacede8a. From the repository root, run the following Python with the verified local files.

~~~python
import json
import math
import struct
from pathlib import Path

pack = Path(".local/assembly")
manifest = json.loads((pack / "manifest.json").read_bytes())
skin, = [r for r in manifest["meshes"] if r["name"] == "Skin   |   Outer surface"]
with (pack / "data.bin").open("rb") as stream:
    stream.seek(skin["offset"])
    points = stream.read(12 * skin["vertices"])
assert len(points) == 12 * 134709
z = [v[2] for v in struct.iter_unpack("<fff", points)]
print(min(z), max(z), max(z) - min(z))
rig = json.loads(Path(".local/rig/a3/rig.json").read_bytes())
for label in ("Femur - left", "Femur - right", "Tibia - left", "Tibia - right"):
    bone = rig["bones"][label]
    print(label, math.dist(bone["head"], bone["tail"]))
~~~

The lowest vertex is at Z = -12.34765911102295 mm. The scalp reaches Z = 1721.044189453125 mm. Scaling around a zero-height plane would move the supporting sole. For a geometric preview preserve the source support plane by scaling offsets relative to that plane. Keep all camera, rig and privacy transformations consistent with the same reference.
