# Whole assembly movement

Run the [static export](../assembly/README.md) first. This BlenderCLI replay opens the pinned source without scripts, verifies its saved REST state at frame 240, switches the armature to POSE and samples three frames from its 30 fps timeline. It never saves the blend. Use the same binary and source revision as the [reference audit](../reference/README.md).

```powershell
& $env:BLENDERCLI_EXE tools/motion/capture.py "$env:STUDY_DIR/Groom.blend"
if ($LASTEXITCODE) { throw "Motion capture failed" }
python tools/motion/verify.py
python -m unittest discover -s tools/motion
```

The private output directory is .local/motion. Each .bin stores little-endian float32 XYZ triples in canonical metres. Apply the mesh vertex arrays in index.json mesh order to a fresh copy of the fixed rest assembly. The remaining triples replace every active hair point in assembly order. Reuse the original material indices, triangles, curve offsets, attachments and radii. The export verifies materials, polygon loops, curve lengths, anchors, weights and radii. The verifier rejects changed triangulation and checks the measured file hashes. Each state has 97,971,984 bytes.

## Observations

Every frame changed positions on all 2,164 meshes across 25 anatomy layers, including all 615 muscle and tendon objects and all 100 viscera objects. No triangle indices changed. Guide root discrepancy was zero at source float precision for 204,380 active guides. The values below are maximum distances from the saved REST surface in millimetres. They include global rigid movement.

| Frame | Muscles and tendons | Viscera | Adipose envelope | Skin |
|---|---:|---:|---:|---:|
| 1 | 426.19 | 73.67 | 433.82 | 436.23 |
| 18 | 448.68 | 63.77 | 458.19 | 460.44 |
| 35 | 397.28 | 70.70 | 404.24 | 406.56 |

These measurements establish discrete evaluated poses only. They cannot distinguish passive deformation from active contraction or certify in-between poses. Do not combine this capture with independent fat overrides. The lowest source skin point reaches 9.39 mm below the world origin plane. Investigate actual floor placement before interpreting that as penetration. Skin triangles intersecting the 670–1030 mm rest-height band span 556.57–1066.56 mm at their posed vertices. Preserve opaque coverage including those extrema. The private binary files contain the complete source surfaces and must stay outside public distribution.
