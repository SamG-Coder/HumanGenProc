# Full-body groom attachment and growth controls

The [Rust evaluator](groom.rs) follows the saved Geometry Nodes group `Groom | Live skin attachment` on all 22 objects. It accepts the evaluated skin in the same object-space millimetres as Blender. [The control table](../../research/hair.csv) records each region's pool, default amount, coarse percentage, point count and pigment. Length and diameter both default to 1. The live extraction checks those defaults against the pinned [frame 240 model](../reference/baseline.json).

| Regions | Attachment and visibility |
|---|---|
| Upper and lower lashes L and R | Four pools of ten-point guides on moving eyelid skin |
| Brow L and R | Two nine-point pools |
| Chest, abdomen, shoulders, upper back, lower back, underarms | Six seven-point pools on the torso and shoulder surface |
| Upper arms, forearms, hand backs, thighs, lower legs, foot tops | Six seven-point pools on the limbs |
| Cheeks, jaw and chin, upper lip, fine facial hair | Four seven-point pools. The first three have zero default visibility |

## Feature correspondence

1. The original strand generator uses seed 511, surface masks and a mix of fixed counts and density sampling. It projects each guide offset onto its anchor triangle's local basis and stores tapered radii. The original builder copies these values to the live curves. The port imports those actual candidate attributes, preserving their order.
2. The modifier retains a guide if its stored rank is at most Amount (0–100%). Retained indices are identities within a pinned region. Thinning never reseeds neighbouring guides. The live comparison includes a zero amount test.
3. The skin’s three ordered vertex positions determine the barycentric root. The tangent is the normalised first edge. The normal is the normalised cross product of that tangent and the second edge. Their cross product in normal-then-tangent order gives the remaining axis. Recompute this frame for every changed skin, including eyelids. Invalid or degenerate triangles return an error.
4. Maturity above Coarse hairs (0–100%) selects fine fibres. Scale local offsets by Length (0.1–2) and radius by Diameter (0.2–2). Fine fibres also receive factors 0.14 and 0.35 respectively. This scales the existing curve shape. The Blender setup supplies no time-dependent growth cycle, scalp guides, dye treatment or age model.
5. Each region uses Principled Hair in melanin mode. The sampled material melanin is checked against the control table. Shader evaluation, lighting, spline interpolation, collisions and visual similarity are outside this geometric check. The runtime viewer must explicitly connect these calculations to its controls before claiming interactive growth.

## Blender replay

[Measured errors](results.csv) cover every evaluated point in the following runs. The position threshold is 0.001 mm and the radius threshold is 0.000001 mm. Empty regions have zero samples. The Rust code receives skin positions and source candidate fields, without the evaluated guide positions as input to its solver.

| Case | Curves | Control points | Maximum position error (mm) |
|---|---:|---:|---:|
| REST 240, saved controls | 204,380 | 1,433,542 | 0.00012303 |
| POSE 18, saved controls | 204,380 | 1,433,542 | 0.00012303 |
| REST 240, fat 32%, amount 100%, coarse 47%, length 1.4, diameter 1.7 | 281,986 | 1,978,084 | 0.00012326 |
| Same as dense, amount zero | 0 | 0 | 0 |

Root and radius errors were zero at source precision. Dense skin positions independently agreed with the converted 32% body composition capture within 0.000063 mm. These checks compare evaluated surfaces in the stated poses. Movement between the samples remains untested.

Run from the repository root. The first three commands use only public files. For the remaining commands supply the BlenderCLI and study paths from [the reference freeze](../reference/README.md). Use a fresh output directory each time. The private binary snapshots contain full geometry and stay under ignored local storage.

```powershell
New-Item -ItemType Directory -Force .local/groom
rustc --edition 2024 --test tools/groom/groom.rs -o .local/groom/tests.exe
& ./.local/groom/tests.exe
& $env:BLENDERCLI_EXE tools/groom/sample.py "$env:STUDY_DIR/Groom.blend" .local/groom/pass1
if ($LASTEXITCODE) { throw "Blender sample failed" }
rustc --edition 2024 -O tools/groom/replay.rs -o .local/groom/replay.exe
& ./.local/groom/replay.exe .local/groom/pass1
```

Source fingerprints (SHA-256) for the local study

| File | Digest |
|---|---|
| strand_gen.py | c874dd98895225cb389dc72e43610c5af66b375307d40700b3a1af7f1745f08c |
| groom.py | f2043f8818a50be5dd1435a57aa96a4f5f921157f3f27e23dd2d39f4b12695cb |
| hair_validate.py | 2f28700399514cf2ad8ccd41faef8d402ef5edc6bee579a9e3b0d8f8975a048a |
| Private extracted guides.bin | f4805f82cc5e26cb127aa68431c03f6284e29fc57d3bf0307e993177463e681d |
