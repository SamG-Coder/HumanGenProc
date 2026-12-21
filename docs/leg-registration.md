# Blender registration and depth study

In **Layers**, toggle **Thigh registration** to compare the two shapes at rest or in motion. Seeded designs start with the correction. Reference mode keeps the original leg shape. The control is a local preview setting. The renderer fits the rest coordinates before applying the recorded walk or other motion. The original action and rig exports remain unchanged.

**Leg depth & heat maps** opens an independent rest study in private builds with both sets installed. Pick front, back or either side. Hover to read a point across five panels, click to pin and use the arrow keys to move. Switch the fit or composition to compare the same ray. Match design resets those two controls. Closing the study leaves the body settings alone.

## Source and limits

The original tissue registration reduced the left quadriceps group from 1,379.04 to 1,091.63 cm³ before subdivision. The right changed from 1,379.04 to 1,093.57 cm³. These are signed closed-mesh volumes from the project's donor and registered arrays. They do not measure the archaeological individual. Generated reference images provided visual comparisons only.

The solver samples anterior profiles at 81 relative femoral heights on each side. It fits one smooth nonnegative displacement with zero slope at the patella and hip boundaries. The least-squares solve stops when the first muscle reaches its source volume. The fitted support ends outside the quadriceps, before the hands. The largest estimated anterior displacement is 21.41 mm at reference height. A change in depth cannot fix width or posterior shape. The source volumes are comparison bounds, not an anatomical ground truth.

BlenderCLI applies this field to 20 T04 meshes and the cumulative skin shapes before posing. The original adipose modifier follows the skin. The reopened render-level quadriceps volumes are 1,199.22 and 1,194.93 cm³, up from 1,089.19 and 1,091.13. The 20 changed meshes had zero triangle intersections with the base skin over 21 rest states. Six had the same self-overlap counts before and after. Whole-scene validation reported the same 27 invalid topology or attribute entries on both files. This is a regional check.

WebGPU applies the same field to the rest surfaces, with a normal and tangent transform. It operates after tessellation. Blender operates before subdivision. The two evaluations can differ slightly. The maps use the web order on unquantized geometry, with 1 mm rays and depths rounded to 1/16 mm. They exclude arms, garment and central pelvic skin. Both sides use the same anatomical coordinate frame. The nearest distance uses a triangle BVH. A projected gap can include several structures and can be negative. Neither gap estimates fat mass.

Across the one million supported seed values the current rest leg inputs reduce to 21 integer compositions and two uniform height scales. At reference height the original 670–760 mm band has 2,044 skin samples and no corresponding adipose shell samples. The mask in the source removes that portion of the backing. Stripes mean missing coverage. Do not infer zero fat. The original median skin-to-nearest-support distances at 12, 24 and 32 percent were 17.57, 27.71 and 35.70 mm. After fitting they are 20.30, 29.72 and 38.04 mm. The correction does not establish a new fat distribution.

## Reproduction with private inputs

From the project root, supply the original pinned assembly, subdivision and composition archives under .local. Use a fresh output directory for the Blender copy. System Python needs NumPy and SciPy.

```powershell
python -B tools/assembly/thigh_restore.py $tissueData .local/leg-audit/replay
$fit = ".local/leg-audit/replay/fit.json"
& $blender tools/assembly/apply_thigh.py $original $fit "$job/Groom-leg.blend"
cargo run --release --locked -p human-procedural --example head_transfer
& $blender tools/assembly/transfer_head.py "$job/Groom-leg.blend" "$job/Groom-fitted.blend"
& $blender tools/assembly/leg_depth.py $original .local/leg-audit/mesh
& $blender tools/assembly/leg_depth.py $original .local/leg-audit/trialmesh $fit
cargo run --locked --release -p human-studio-bake --example leg_depth -- .local/leg-audit/mesh .local/leg-audit/maps
cargo run --locked --release -p human-studio-bake --example leg_depth -- .local/leg-audit/trialmesh .local/leg-audit/trialmaps
python -B scripts/build_hybrid.py .local/study --from-bake $installed --leg-depth .local/leg-audit/maps
python -B scripts/leg_depth_browser.py --url http://127.0.0.1:8416/
```

Start the new studio on the indicated port before the browser check. The installer verifies both sets. Each projection downloads on demand with a small digest index. No source volumes, model copies or maps belong in the public repository.

The calibrated browser bake already fits the neural and scalp surfaces to the retained cranium. The head transfer carries those displacements back to an editable Blender copy, including the skin basis displacement on its incremental keys. Keep the original as the pinned bake input to avoid applying either registration twice. Recheck any changed input before updating a digest.
