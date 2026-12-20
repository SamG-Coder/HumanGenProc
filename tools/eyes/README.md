# Full assembly gaze captures

The frozen Groom file has one gaze controller named `Gaze | degrees and lids`. The earlier `eye.py` experiment included Blink L and Blink R. The later `integrate.py` omitted them, as does the live controller. The current data supports lid follow during gaze only. Never equate downward gaze with eye closure.

| Control | Saved interface bounds in degrees | Measured samples |
|---|---|---|
| Look left | −55 to 55 | Frame 256 at +23, frame 273 at −24 |
| Look up | −60 to 48 | Frame 291 at +16, frame 310 at −21 |
| Converge | 0 to 12 | Frame 351 at 5 per eye |

Globe.L and Globe.R use a directional ellipse. Positive horizontal rotation is anatomical left. Subtract convergence from the left horizontal angle and add it to the right. Divide both horizontal and vertical components by the larger of one and their normalised Euclidean length. The horizontal divisor is 54.4 outward and 53.3 inward. The vertical divisor is 47.3 upward and 59.5 downward. These are model settings. The independent Python check verifies the resulting local X and Z angles against the live Blender outputs. The five binary states replay evaluated samples and supply no continuous gaze solver.

## What moved

- For each sample, compare all 2,164 evaluated meshes and all active guide roots to the [pinned assembly](../assembly/README.md). Frame 240 must match exactly. Keep the armature in REST and body fat at 12%. The animation sets 15.60641% at frame 351. Override only this setting in memory to isolate convergence.
- Horizontal and convergent gaze change 36 meshes including bilateral sclera, cornea, lens, retina, iris, six extraocular muscles per eye and estimated conjunctiva. Skin and lashes stay fixed on those samples. Vertical gaze changes 46 meshes, including both tarsal plates, levators, palpebral orbicularis, outer skin and adipose shell. Upper lash points travel up to 5.643 mm on downward gaze. See [recorded per-object maxima](summary.json) in millimetres relative to rest, before conversion to metres.
- **Open defect in the source**. The six vertices of Zonular fibres.r have mean X +20.768 mm despite the right lens mean X −32.641 mm. Left fibres and lens average +32.780 and +32.761 mm. The misplaced right object travels 21.48 mm at +23° gaze. Keep this visible in review. No mirrored replacement or hand correction is included.
- The ordered polygon loops and material indices stay constant. Some estimated lining polygons change triangulation under deformation. Each sample lists these objects. The runtime retains base triangle connectivity, so comparisons establish vertex correspondence only. Surface contact and optical shading require separate checks.

## Reproduce

Use the same BlenderCLI build as the [freeze](../reference/README.md) after creating the private assembly. Keep all binary streams local. Each stores little-endian float32 XYZ positions in canonical metres for changed meshes in ascending manifest order, then all active guide positions in manifest order. The private index records mesh IDs, lengths and hashes.

```powershell
& $env:BLENDERCLI_EXE tools/eyes/capture.py "$env:STUDY_DIR/Groom.blend"
if ($LASTEXITCODE) { throw "Gaze extraction failed" }
python tools/eyes/verify.py .local/eyes
```

The public checks use the recorded summary only.

```sh
python tools/eyes/verify.py
python -m unittest discover -s tools/eyes
```
