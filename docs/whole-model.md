# Whole-model build and audit

## What is running

The shared Rust renderer opens 2,164 evaluated meshes across 25 layers and 204,380 active hair guides. The source is Groom.blend in REST at frame 240 and 12% body fat. Read [the feature map](feature-map.md) alongside [the source review](provenance.md). The [source register](../research/provenance.csv) tracks original inputs and the [feature register](../research/features.csv) distinguishes scene controls from earlier experiments.

| Measurement | Original viewport | Render settings |
|---|---:|---:|
| Vertices | 6,730,790 | 12,471,853 |
| Polygons | 11,302,331 | 15,893,563 |
| Mesh triangles | 13,408,377 | 24,886,457 |

These totals exclude hair ribbons. The [457 render-only modifiers](../tools/quality_mesh/README.md) affect 374 muscle and tendon meshes, eight heart and vessel meshes and 75 viscera. The skin surface retains its original resolution. Eight zero normals are flagged for fallback shading.

Design supports 21 measured composition captures from 12% through 32% in one-point steps. Height, diet and grooming have separate controls. Only a detail change reloads the static baked anatomy. The original archive retains five gaze samples and walk frames 1, 18 and 35 for offline use. The [render supplement](../tools/render_states/README.md) also corrects their changed triangle diagonals. The design editor never selects a motion capture or silently resets the selected body to 12%.

Driver arithmetic, muscle deformation, skin response and resistance have separate offline comparisons. The viewer loads evaluated snapshots. It cannot yet run those solvers together for arbitrary poses. The rig census and earlier experiments do not establish an independent blink control in the saved scene. Source defects remain relevant, including the displacement of right zonular fibres relative to the lens.

## Local build

Use a trusted checkout, the matching BlenderCLI build and the original study folder. The public clone alone cannot render the study. Keep the private data on a trusted workstation. Local clients can read model bytes, so the age prompt and display cover do not protect files on disk.

1. Set BLENDERCLI_EXE and STUDY_DIR as described in [reference freeze](../tools/reference/README.md). Check the complete original study with the command below. Run the freeze in a fresh output directory and then the [assembly export](../tools/assembly/README.md).
2. Generate [render geometry](../tools/quality_mesh/README.md), [skin samples](../tools/skin/README.md) and both [tissue colour streams](../tools/tissue_material/README.md).
3. Capture [motion](../tools/motion/README.md), [fat](../tools/fat/README.md), [eyes](../tools/eyes/README.md) and [posed render surfaces](../tools/render_states/README.md). Keep these packs under the ignored .local directory.
4. Build the [beard bank](../tools/beard_pack/export.py) and collect the 44 verified files with `python scripts/build_runtime.py --archive-only`. Keep the resulting `.local/runtime/model.hgp` private. The portable editor can be built from this archive later without access to Blender or the individual studies.
5. Follow the [standalone build](../README.md#standalone-studio). The native and browser viewers use the same WebGPU renderer. The extra commands below verify the original study and open the independent native viewer.

~~~powershell
python scripts/evidence_guard.py (Split-Path $env:STUDY_DIR -Parent)
~~~

~~~powershell
cargo run --release --locked -p human-body-desktop
~~~

## Matched camera measurements

The [aggregate comparison](../tools/appearance/comparison.json) records the original opaque blue guard run. The original [Cycles captures](../tools/appearance/README.md) and live Edge WebGPU canvas used 1100 × 1200 pixels with no image resizing. The interior excludes the protected band. Mean absolute RGB channel differences use 0–255 display values. The silhouette measurement searches near the projected skin and omits unavailable edge matches.

| Front view | Paired edges / eligible | Mean edge distance | 95th percentile | Interior mean RGB error |
|---|---:|---:|---:|---:|
| Head | 2,124 / 2,125 | 0.722 px | 2 px | 17.79 |
| Body | 2,054 / 2,076 | 0.736 px | 2 px | 19.51 |

These figures describe the initial complete render build at 09c6462. The WebGPU light approximation loses cast shadows beneath the brows and nose. Skin shows coarser mottling and iris reflections are simpler. Sampled vertex colours do not reproduce the full procedural shader or Cycles light transport. Front contours cannot establish hidden-layer or animation accuracy.

After the private captures, use Python with Playwright, Edge, Pillow, NumPy and SciPy. The tools flag enables experimental WebMCP tests in a disposable profile. Omit it for the ordinary browser path.

~~~powershell
python scripts/assembly_browser.py --tools fat/32 fat/22 fat/12
python tools/appearance/compare.py .local/appearance
~~~
