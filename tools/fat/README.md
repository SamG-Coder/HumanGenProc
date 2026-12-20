# Whole-assembly body fat replay

Run the [full assembly export](../assembly/README.md) first. In a private checkout run the following from the repository root with the same BlenderCLI build and study directory.

```powershell
& $env:BLENDERCLI_EXE tools/fat/sample.py "$env:STUDY_DIR/Groom.blend"
if ($LASTEXITCODE) { throw "Body fat replay failed" }
python tools/fat/verify.py .local
```

A public clone can run the ledger checks and tests without the private data.

```sh
python tools/fat/verify.py
python -m unittest discover -s tools/fat
```

## What is captured

Evaluate frame 240 with the armature held in REST. Change only the Body fat percent property from its saved 12% to each integer from 13 through 32. Restore 12% and require the original positions on every mesh and guide. At each step compare all 2,164 meshes, including the original triangulation, polygon mapping and material assignments. Check curve counts, strand boundaries, radii, anchors and weights against the original. Compare each evaluated root with its updated skin triangle, requiring less than 0.001 mm separation. The recorded error is at Blender source precision in world millimetres. A separate reader must retest after conversion to metres.

The [ledger](baseline.json) records SHA-256, bytes and the maximum Euclidean displacement in millimetres for each changed mesh, in the order listed below. The ledger includes the number of strands with at least one moved control point. No displacement threshold is used to classify a change.

| Mesh index | Surface | Maximum displacement at 32% |
|---|---|---:|
| 57 | Subcutaneous envelope | 64.1651 mm |
| 1000 | Left marginal conjunctiva estimate | 2.0169 mm |
| 1001 | Right marginal conjunctiva estimate | 1.9936 mm |
| 1652 | Skin outer surface | 64.1676 mm |

The source contains 20 incremental shape keys above the base on both the skin and adipose meshes. The latter also uses live skin conformance, subdermal offset and solidification. Skin uses margin and gaze nodes, pre-pose shape capture, armature deformation, tension and compression, and a privacy modifier. The saved resistance is 0.68. Skin perfusion is 0.18 with pulse amount 0.018 and pulse rate 90. These values document the input state. The replay preserves evaluated positions only. It does not reproduce dynamic resistance, perfusion shaders, or how the tissue should behave during motion. The ocular displacement is inherited from this model and needs separate anatomical review.

## Private layout

The original 12% state comes from the assembly. Each additional .local/fat/PERCENT.bin holds tightly packed little-endian f32 triples in metres, ordered as (x, z, −y) / 1000 from the source. First come all vertices for each changed mesh in ascending manifest index. Then come all 1,433,542 active guide points in original manifest order, including unchanged points. Each file is 22,092,012 bytes. Apply each to a fresh base. Fixtures are single settings and cannot be overlaid on other states.

Keep these private files outside any public distribution. The validator selects all skin triangle vertices belonging to the opaque source material through the polygon mapping and checks their heights against the 0.60 to 1.08 metre protection band. This verifies a static source box only. It cannot establish full coverage from an arbitrary camera or in motion.
