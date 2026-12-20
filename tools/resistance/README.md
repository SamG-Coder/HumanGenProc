# Live skin resistance comparison

The saved Groom scene retains the pressure-free membrane correction from the earlier skin study. The graph captures the current body shape as a per-point Dermal reference immediately before the walking armature. The Rust solver accepts that reference and the posed, uncorrected vertex array in local millimetres. These arrays must share indices and the original polygon loop order.

For each directed polygon corner, sample the successor. Let L and R denote posed and rest lengths in millimetres. The corner displacement is the vector to the successor multiplied by

    (1 - R/L) * min(0.24 + 2 * max(L/R - 1, 0), 0.92)
              * resistance * 3 / max(R, 2.5)

Average outgoing corrections at each point, update all positions simultaneously and repeat four times. A zero current edge contributes zero displacement. A collapsed rest edge is rejected. The saved resistance of 0.68 is dimensionless. The graph has no time integration, tearing, calibrated elastic modulus or stress limit.

## Reproduce

With the trusted BlenderCLI and private study configured as in [the freeze](../reference/README.md), run from the repository root.

```powershell
& $env:BLENDERCLI_EXE tools/resistance/extract.py "$env:STUDY_DIR/Groom.blend"
if ($LASTEXITCODE) { throw "Resistance probe failed" }
cargo test --release -p human-resistance -- --include-ignored --nocapture
```

The private probe evaluates a non-rendering copy ending immediately after the tension graph. It writes numerical comparisons only in .local/resistance. The original object retains coverage, no images are produced and no scene is saved. Keep private samples out of exports. The test sets frame first because the timeline writes the fat control. It then sets fat and updates the dependency graph before testing resistance 0, 0.68 and 1.

## Observed maximum Euclidean vertex errors

Each comparison uses all 145,042 graph vertices, 289,928 polygons and 869,868 corners. The Rust input uses the actual Blender zero-resistance pose, so this tests the correction step independently of the armature. The tolerance is 0.001 mm. The 99th percentile error was zero for each case.

| Pose | Frame | Fat (%) | Resistance 0.68 (mm) | Resistance 1 (mm) |
|---|---:|---:|---:|---:|
| Rest | 240 | 12 | 0 | 0 |
| Walk | 53 | 12 | 0.00006104 | 0 |
| Walk | 159 | 12 | 0.00006992 | 0 |
| Walk | 53 | 18 | 0.00012302 | 0 |
| Walk | 159 | 32 | 0.00006104 | 0 |

The protected display mesh has 134,709 vertices including eight coverage vertices. Solving on that downstream topology gave a maximum 3.58 mm discrepancy at walking frame 53. The missing faces remove neighbours. Run the solver upstream of the coverage step and preserve the latter before presenting any model. The current static assembly already carries evaluated skin, so a second correction on it would be wrong. The fixture does not test a runtime skin rebind, rendering or full walk.
