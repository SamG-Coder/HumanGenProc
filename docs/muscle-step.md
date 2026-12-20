# Walk muscle measurements

Select walk frame 1, 18 or 35 to pair the displayed Blender pose with measurements of the same frame. The [Rust selector](../crates/life/src/muscle.rs) rejects other frames. The [source capture](../tools/muscles/README.md) uses the 12% body fat model at its original viewport topology. The renderer adds [subdivision](../tools/quality_mesh/README.md) to 374 T04 surfaces after deformation. The comparison keeps the original vertex correspondence.

| Frame | RMS movement from rest (mm) | Largest movement (mm) | RMS shape change (mm) | Largest replay error (mm) |
|---|---:|---:|---:|---:|
| 1 | 111.173 | 426.186 | 4.556 | 0.000618 |
| 18 | 95.785 | 448.682 | 4.724 | 0.000572 |
| 35 | 75.798 | 397.275 | 4.761 | 0.000538 |

Movement includes the body translating and rotating. Shape change measures what remains after separately fitting a translation and proper rotation to each mesh. For both RMS measures each of the 1,067,517 vertices gets one vote. More densely sampled areas have greater influence. T04 covers 615 muscle, fascia and tendon meshes. Frame 35 has less overall movement than frame 1 and slightly more shape change. Neither quantity measures muscle activation, force or growth.

The last column comes from the independent [dual-quaternion replay](../tools/muscles/replay.rs) against the [pinned Blender samples](../tools/muscles/baseline.json). It describes algorithm agreement. Anatomical accuracy and exercise response remain unknown. No growth or diet multiplier enters this measurement.

## Reproduce the measurements

Run the [private capture and replay](../tools/muscles/README.md) first. From the repository root run the following Python with NumPy, setting root to the verified capture directory. The script reads only hashed numeric buffers and JSON. It verifies that every single-bone mesh retains its rigid shape within 0.001 mm. The final three columns printed are the unrounded movement RMS, movement peak and shape change RMS.

~~~python
from pathlib import Path
import hashlib, json
import numpy as np

root = Path(".local/muscles/run1")
pin = json.loads(Path("tools/muscles/baseline.json").read_bytes())

def read(name, expected):
    data = (root / name).read_bytes()
    assert hashlib.sha256(data).hexdigest() == expected
    return data

meta = json.loads(read("index.json", pin["index_sha256"]))
bind = read("bind.bin", pin["files"]["bind.bin"])

def points(data, offset, count):
    return np.frombuffer(data, "<f4", 3*count, offset).reshape(-1, 3).astype(float)

for frame in meta["frames"]:
    name = f"{frame}.bin"
    pose = read(name, pin["files"][name])
    offset = 28 * len(meta["bones"])
    count = 0
    peak = motion = residual = 0.
    for row in meta["meshes"]:
        n = row["vertices"]
        x = points(bind, row["offset"], n)
        y = points(pose, offset, n)
        offset += 12*n
        count += n
        d2 = ((y-x)**2).sum(axis=1)
        motion += d2.sum()
        peak = max(peak, d2.max())
        x -= x.mean(axis=0)
        y -= y.mean(axis=0)
        u, _, vt = np.linalg.svd(x.T @ y)
        if np.linalg.det(u @ vt) < 0:
            u[:, -1] *= -1
        error = x @ (u @ vt) - y
        residual += (error**2).sum()
        if len(row["bones"]) == 1:
            assert np.linalg.norm(error, axis=1).max() < .001
    assert count == pin["vertices"] and offset == len(pose)
    print(frame, np.sqrt(motion/count), np.sqrt(peak), np.sqrt(residual/count))
~~~
