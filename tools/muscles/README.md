# Muscle and tendon transfer

The [rest pin](../reference/README.md) contains 615 T04 meshes and 1,067,517 vertices. That collection includes tendons, fascia and other named parts. Counting meshes does not count independent muscles. All use the preserve-volume armature modifier. Of those, 55 use one bone and 560 use multiple bones. Across the collection 180 deform bones contribute 5,083,686 positive vertex weights. Every vertex has a unit weight sum within 0.00001. No T04 mesh uses shape keys. Twenty have an upstream gaze node group.

## What ran

The extractor checks the evaluated geometry digest for each rest mesh, saves weights and deform-bone IDs in original order, and records Blender world-space bone transforms and evaluated vertices at three walk poses. Each pose must retain topology. Only the in-memory rig switches to POSE. Two extractions yielded identical binding and pose binary digests. Private data and per-mesh results stay under .local.

The standalone Rust replay constructs dual quaternions from the actual pose rotations and translations. It aligns quaternion signs, blends per vertex, normalises and transforms each rest vertex. Posed Blender vertices are comparison targets only. The [pinned measurements](baseline.json) cover 3,202,551 vertex comparisons. Each mesh moved by over 0.01 mm at one or more vertices in each sample.

| Frame | Maximum error (mm) | RMS error (mm) |
|---|---:|---:|
| 1 | 0.000618 | 0.000131 |
| 18 | 0.000572 | 0.000168 |
| 35 | 0.000538 | 0.000120 |

The 0.001 mm gate measures algorithm reproduction. Anatomical placement remains uncertain. These data cover the saved 12% composition and viewport tessellation only. Upstream gaze effects are frozen at the reference setting. Any gaze change needs its own prepass before armature evaluation. Nonrigid bone scaling, render-only subdivision, arbitrary frames, force production and independent muscle activation are outside this check. A skinning weight is not a measured tendon insertion. The editor does not invoke this offline verifier.

## Reproduce

Use the [verified freeze mapping](../reference/README.md) from the same BlenderCLI build. Run from the repository root. The capture directory must be new.

~~~powershell
New-Item -ItemType Directory -Force .local/muscles
rustc --edition 2024 --test tools/muscles/replay.rs -o .local/muscles/tests.exe
& ./.local/muscles/tests.exe
python tools/muscles/verify.py
rustc --edition 2024 -O tools/muscles/replay.rs -o .local/muscles/replay.exe
& $env:BLENDERCLI_EXE tools/muscles/extract.py "$env:STUDY_DIR/Groom.blend" .local/freeze/run1/mapping.json .local/muscles/run1
if ($LASTEXITCODE) { throw "Capture failed" }
python tools/muscles/verify.py .local/muscles/run1 .local/muscles/replay.exe
~~~

The no-argument Python check validates public summary invariants only. Use the local replay for fidelity. Inspect float and build differences before changing a pin.

## Private transfer format

Use little-endian scalars. The index lists mesh and bone order, offsets, modifiers and digests. In bind.bin each mesh has a contiguous world-space f32 XYZ array in study millimetres followed by influences (u32 local vertex, u32 global bone, f32 weight). Each pose starts with all bone transforms (f32 quaternion WXYZ and translation XYZ in mm), followed by world-space reference positions in the same mesh order. The replay emits per-mesh residual statistics and motion in errors.csv. All source binaries remain subject to the [research terms](../../research/README.md).
