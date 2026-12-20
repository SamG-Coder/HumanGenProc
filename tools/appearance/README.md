# Cycles appearance reference

Use the [original frozen Blender study](../reference/README.md) to compare the protected assembly against the WebGPU front camera. These are private reference renders. They do not replace the interactive renderer.

From the repository root, run the following with BlenderCLI and the original study folder. The final local check requires Pillow. Without a folder argument the verifier checks the five [lighting records](lights.json) alone.

~~~powershell
& $env:BLENDERCLI_EXE tools/appearance/render.py "$env:STUDY_DIR/Groom.blend" head
if ($LASTEXITCODE) { throw "Head reference failed" }
& $env:BLENDERCLI_EXE tools/appearance/render.py "$env:STUDY_DIR/Groom.blend" body
if ($LASTEXITCODE) { throw "Assembly reference failed" }
python tools/appearance/verify.py .local/appearance
~~~

The render checks source hashes, all 2,164 evaluated mesh counts and material slot names, and active guide counts in all 22 groom regions. It uses rest frame 240, 12% body fat, the original five disk lights, materials and world. Cycles uses 64 denoised samples. The local reference used OptiX on an RTX 5080, AgX Medium High Contrast, exposure +0.1 and gamma 1. The original hair inspection script used 48 samples and a different crop. No Blender file is saved.

Both views use square pixels at 1100 × 1200, yaw and pitch zero. The orthographic vertical span in millimetres is 2000 / (0.99 × zoom). Blender horizontal sensor fit multiplies that span by 1100 / 1200. Head focus is at 1598 mm with zoom 7. Whole-body focus is at 865 mm with zoom 1. The head crop cannot include anatomy below 1450 mm. The full view retains the original opaque privacy surface and adds a camera-facing blue plane across ±250 mm and heights 520–1100 mm. This is a front-view-only guard. Never reuse these camera assumptions for animation.

For lighting conversion, positions are Blender world millimetres and axes are normalized emitter directions. Apply the basis change (x, z, −y) and convert lengths to metres. Disk lights use size_mm as diameter. Ignore size_y_mm for this shape. Keep energy, scene units, distance attenuation and colour management consistent before comparing pixels.

Compare against the raw WebGPU canvas at the same resolution and focus. Exclude the guard and background from colour comparisons. In the initial diagnostic renderer, layer colours replaced the skin and eye materials, guide lines lacked physical thickness, and key/fill shading omitted the reference colour transforms, rim lights, shadows and multiple scattering. Geometry checks alone cannot establish appearance parity. The source head also shows isolated bright points above the viewer-left brow. Inspect them in the original before classifying them as conversion errors.

## Pixel comparison

Place the two unscaled WebGPU canvas captures at .local/appearance/web-head.png and .local/appearance/web-body.png. Both must use the frozen state, full layer mask, zero yaw and pitch and the framing above. This check requires NumPy, SciPy, Pillow, Python 3.11 or newer and the [verified local assembly](../assembly/README.md).

~~~sh
python tools/appearance/compare.py .local/appearance
python -m unittest discover -s tools/appearance
~~~

The script reads images without registration, warping or resizing. Errors are computed directly on RGB code values from 0 to 255. MAE and RMSE cover all selected channels. The 95th percentile uses absolute channel errors. An exact pixel requires three equal channels. The whole-canvas comparison includes the backdrop and opaque cover. The separate guard core tests the front central rectangle inside ±210 mm at heights 545–1080 mm. Opaque blue colour varies with the colour transform.

The interior comparison projects all skin triangles from the pinned binary into screen coordinates and takes the union of their scanline intervals. It erodes the mask by three pixels and excludes the entire 515–1105 mm band. Central face metrics restrict that mask to ±58 mm and heights 1510–1655 mm. These regions can include projected hair or eyes. They cannot isolate an individual shader.

For each left or right silhouette crossing, require eight consistently classified samples on each side and omit the protected band. Find the strongest adjacent RGB channel change within six pixels of that predicted crossing. At least ten levels of contrast are required to score an edge. Report eligible, detected and paired sample counts alongside differences. Paired error measures the distance in pixels between detected boundary locations. Also report each renderer's fraction within one pixel of the projected skin. This is a local contour test. Fine hair and shadows can move an edge, the ears can have thin gaps and severely misregistered contours can go undetected. Inspect missing samples and interior errors before interpreting agreement.
