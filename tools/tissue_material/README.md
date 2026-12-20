# Tissue shader samples

The original Ivory material uses a constant linear base colour. The 23 other materials in the [base report](baseline.json) use Blender noise, ramps, insertion attributes or multiplication. The [render report](render.json) repeats the evaluation after switching the 457 render-only subdivision modifiers to the recorded render settings.

Each pass opens the same pinned scene in a disposable process at REST frame 240. The extractor groups samples by assigned material slot and copies the connected Base Color branch into a temporary Geometry Nodes graph. Rest grain and Insertion blend come from evaluated mesh attributes. Missing inputs evaluate as zero. Coordinates are never saved to the material output. The sampled field is stored in scene-linear RGB8, rounded to nearest. The [renderer lookup](../../crates/body-render/src/pages/tissue.rs) supplies roughness and uses the sampled mean as fallback when point data is unavailable.

| Field | Material slots sampled | Slot-point samples | Packed bytes |
|---|---:|---:|---:|
| Base | 2,790 | 7,647,898 | 26,697,567 |
| Render overrides | 841 | 12,814,741 | 38,444,223 |

Traverse the corresponding mesh manifest in order, then each slot, then each vertex. Slots have full point spans so shared vertices can resolve different colours at a material seam. Base slots outside Ivory and Tissue use zero-filled spans, ignored by this lookup. The render override uses only entries in the render manifest. Two independent runs produced matching byte hashes for both fields.

## Reproduction

Prepare [the complete assembly](../assembly/README.md) and its render-level override first. Use the same trusted executable and study directory.

~~~powershell
& $env:BLENDERCLI_EXE tools/tissue_material/extract.py "$env:STUDY_DIR/Groom.blend" attributes
if ($LASTEXITCODE) { throw "Base sampling failed" }
& $env:BLENDERCLI_EXE tools/tissue_material/extract.py "$env:STUDY_DIR/Groom.blend" render
if ($LASTEXITCODE) { throw "Subdivision sampling failed" }
python tools/tissue_material/verify.py .local/tissue
~~~

Run python tools/tissue_material/verify.py without arguments to check public measurements only. Keep the sampled colour fields private under the same terms as the source adaptation.

## Limits

Interpolation of sampled point values misses within-face changes in procedural noise. Quantisation adds up to half a channel step of error. A tissue slot's roughness is scalar. The reports retain coat and subsurface values for comparison. The sampled RGB array does not implement Cycles lighting, derivatives for bump, subsurface transport, coat or optical effects. The pinned cloth-free anatomy uses separate opaque protection during display. This extraction does not render any image.
