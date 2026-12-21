# Procedural tissue materials

The default studio bake writes shader instructions for 8,130,409 Full vertices and 2,265,117 Viewport vertices. The other fixed vertices use a constant ivory material (4,472,559) or optical functions (42,018). Counts include page and material duplicates. Geometry, guide bindings and original study measurements remain private.

## What runs where

* Rust builds material frames from the original control surfaces in millimetres. It uses world coordinates, principal axes or a fan projection. Principal axes have ambiguous signs. A small set of source colours determines their orientation. The baker can reuse the saved orientation bits. The browser receives the transforms. For the rectus insertions, incident cord faces and two neighbour passes determine the muscle-to-cord blend.
* Blender smooths positions by subdivision but interpolates its point attributes linearly. The [page codec](../crates/capture-codec/src/surfaces/grain.rs) regenerates the difference from parent corners and edge midpoints. The shader uses signed ten-bit offsets in 1/256 mm units. The interval is limited to roughly two millimetres per axis. A sparse correction to the encoded word preserves the exact instruction at page seams.
* During upload, [WebGPU](../crates/body-render/src/grain_upload.wgsl) runs the [16 tissue profiles](../crates/body-render/src/tissue.wgsl) once in the destination vertex buffer. Each instruction supplies a frame or insertion weight, roughness and profile. The shader evaluates the source noise scales, fractional octave blending, colour ramps and fine contrast. A workgroup touches at most 128 vertices in one draw. The index ranges and optical draws stay intact. Orbiting and editing body composition reuse the resulting buffer.
* Rust generates the editable skin and fat fields at rest, including four noise fields, cellular pore distances, the fat ramp and predictions for vascular response, pulse lag and orbital falloff. Exact corrections retain the original drivers. The [editable recipe](../crates/capture-codec/README.md#editable-anatomy) at `cfa140a` uses `HGPEDR03` and restores all 59,703,130 original bytes, including the rest groom. Shader calculations are tied to rest coordinates so texture grain follows the surface. The ocular lining uses a spline. Bulbar opacity comes from radial intersections with the sclera.
* The surface shader samples the covered part of a multisampled triangle. This avoids large colour excursions from sampling outside thin edges. Hair glints, ribbon coverage and the garment weave remain analytic. Skin attachments, curve controls and exact corrections from the private model determine the strand positions.

Full fixed material payloads fell from 6,805,875 to 245,340 bytes, excluding the manifest with the per-mesh transforms. Viewport material payloads fell from 2,041,861 to 76,406 bytes. These figures count compressed material planes. See [the end-to-end measurements](studio-performance.md) for whole-package costs.

## Compile material controls

At `cfa140a`, the [material compiler](../apps/studio-bake/src/materials.rs) can convert the original verified source archive once. The resulting `HumanGenProc/MaterialControls1` archive supports repeat procedural bakes without the three sampled tables below. It retains the other private inputs, including geometry, guides and body compositions.

| Original source entry | Bytes |
|---|---:|
| `skin/attributes.bin` | 5,927,196 |
| `tissue/attributes.bin` | 26,697,567 |
| `tissue/render.bin` | 38,444,223 |
| Total removed | 71,068,986 |

The replacement `materials/controls.bin` occupies **1,706,596 bytes**. It expands to 3,235,180 bytes, comprising two triples for each of 134,709 skin vertices and one orientation byte per mesh for 2,164 meshes. The triples hold rest grain coordinates and corrections for vascular response, pulse lag and orbital falloff. The baker checks the uncompressed size and SHA-256 before rebuilding the fields. The source archive shrank from 2,201,710,764 to 2,132,348,080 bytes. These are private build inputs. The [browser transfer](studio-performance.md#integrated-build-at-cfa140a) is measured separately.

Build the web bindings and server as in the [standalone instructions](../README.md#standalone-studio). Use a new file for the controls and a new directory for each bake.

~~~powershell
cargo build --release --locked -p human-studio-bake
$bake = "target/release/human-studio-bake.exe"
& $bake --compile-materials .local/runtime/model.hgp .local/material-controls.hgp
& $bake .local/material-controls.hgp .local/studio-controls
~~~

The original archive remains necessary for `--legacy` and `--surface-fields`. The controls archive also supports `--calibrate-normals` with a separate reference file.

## Build and compare

Use the [standalone build](../README.md#standalone-studio) for the procedural version. For the calibrated build first follow the [reference instructions](surface-reference.md). Use the same procedural input for both calibrated bakes. The commands below use the compiled controls. The calibration option keeps 4,035 fixed normal components whose difference exceeded one signed-byte step. It adds no reference texture samples. Both modes use generated editable normals and eye opacity.

~~~powershell
$bake = "target/release/human-studio-bake.exe"
& $bake .local/material-controls.hgp .local/shader-calibrated --calibrate-normals .local/reference.hgf
& $bake .local/material-controls.hgp .local/calibrated-raw --raw --calibrate-normals .local/reference.hgf
python scripts/layer_crosswalk.py --bake .local/calibrated-raw/bake
~~~

Run the two private servers on ports 8368 (revision 2 reference) and 8371 (calibrated procedural). Use the same web bindings, GPU and browser. The comparison needs Playwright, Edge, Pillow, NumPy and scikit-image. The captures are local and each destination must be new.

~~~powershell
python scripts/visual_match.py .local/reference-views --url http://127.0.0.1:8368/
python scripts/visual_match.py .local/procedural-views --url http://127.0.0.1:8371/ --against .local/reference-views --enforce
~~~

The [comparison](../scripts/visual_match.py) checks the pinned reference manifest, camera controls, geometry counts and active layers. It uses the union of both foreground masks, rejects empty comparisons and compares 79 exported 1100 by 1200 PNGs at seed 838865. The 26 isolated layers include small structures that can be hidden in a full-body view. Extra front, side, back and 16x eye views use matching background exports. Luminance SSIM uses a Gaussian window. RGB errors are measured separately in display bytes. A 32 by 32 patch uses a denominator of at least 64 pixels to limit isolated sample noise.

| Per-view criterion | Acceptance | Worst calibrated result |
|---|---:|---:|
| Foreground SSIM | at least 0.995 | 0.996258 |
| Mean absolute RGB error | at most 0.5 | 0.329 |
| 99th percentile of peak channel error | at most 12 | 10 |
| Largest local mean error | at most 6 | 5.460 |
| Largest single-channel error | at most 40 | 38 |

Both calibrated builds, `7486ac9` and `cfa140a`, passed these limits against the Blender-verified reference. Eight of 79 foreground views matched that reference exactly in each run. Full body, head, profile, beard and both endpoint composition views differed by at most one channel step. The lowest structural score came from the isolated eye muscles. Fitting the frame after draping leaves local grain differences there. The version without normal calibration had a peak of 82 in a neural close-up. The original pixel-exact browser checks remain in `design_browser.py` for legacy bakes. The reference comparison uses a rendering of Blender-verified attributes under the same real-time lighting. It cannot validate tissue anatomy, invisible surfaces or a Cycles image.

### Direct comparison between builds

The two calibrated builds also had identical Full manifest hashes and matching camera, design, layer and inventory records. Comparing the decoded 1100 × 1200 exports directly, **72 of 79 images matched in every channel**. The other seven differed at 349 pixels in total. Each of the 359 changed RGB components moved by one level out of 255. Alpha was identical throughout. Two front views of the isolated bulbar surfaces accounted for 343 of those pixels, with 328 in the 16× eye crop and 15 in the 6× head crop. The beard view differed at two pixels. Full, restored, Viewport and chest trim each differed at one pixel.

This comparison uses every pixel in the 79 paired images. The reference thresholds above use foreground masks. The six background captures and the editor screenshot are excluded from the paired image count.

## Skin and adipose contact

Matching the reference alone preserved two small yellow spots on the scalp and cheek. Both came from a reversed adipose offset incident to a very short skin edge. The [contact pass](../crates/body-render/src/pages/contact.rs) matches the ordered shell points to skin, excluding eyelid supports and fitting boxes. It searches for edges shorter than a tenth of the original 1.4 mm offset and requires the displacement to oppose the neighbouring face normals. This is a numerical test for this mesh revision.

Only two sites qualify. The renderer keeps the area weights of their neighbouring faces and evaluates the direction on the current skin after each composition change. It preserves the two segment lengths and updates the affected normals. Four display vertices move. The captured arrays, source skin, topology and composition digests stay intact. The calibrated reference and procedural renderer share this correction for the material comparison above. Legacy viewing keeps the original offsets.

The [independent test](../crates/body-render/src/pages/contact/tests.rs) casts rays through both reported pixels and follows the same local points at every whole percentage from 12 to 32. All 42 rays originally hit fat ahead of skin by at least 0.597 mm. All hit skin first after projection, by at least 3.56 mm along the camera axis. These are viewing depths and do not measure tissue thickness. In the 14% head export the correction changed 31 pixels by more than three levels, with a peak change of 109. The shader thresholds above remain unchanged. This limited test does not rule out other intersections.

~~~powershell
cargo test --release --locked -p human-body-render contact:: -- --include-ignored --nocapture
~~~
