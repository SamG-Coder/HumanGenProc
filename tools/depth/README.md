# Assembly depth audit

This local test checks the [M0 pin](../reference/README.md) at frame 240 in REST only. Two BlenderCLI processes reproduced [the summary](baseline.json) and all 54 protected plot hashes. The measured 13,408,377 loop triangles cover all 2,164 anatomical meshes. This triangulated count differs from the 11,302,331 original polygons.

| View | Occupied pixels | Occupied pixels inside mask |
|---|---:|---:|
| Front | 599,417 | 376,710 |
| Side | 376,326 | 215,967 |

## Reproduce on Windows

Run from the repository root with Rust supporting edition 2024. Use the same trusted BlenderCLI and study paths as the reference freeze. The commands assume the private mapping was generated in .local/freeze/run1. Keep the library, plots and local report under .local. The last step checks every frame byte against the measured digest and independently verifies every masked pixel.

```powershell
python tools/depth/verify.py
New-Item -ItemType Directory -Force .local/depth
rustc --edition 2024 --test tools/depth/raster.rs -o .local/depth/tests.exe
& ./.local/depth/tests.exe
rustc --edition 2024 --crate-type cdylib -O tools/depth/raster.rs -o .local/depth/raster.dll
& $env:BLENDERCLI_EXE tools/depth/audit.py "$env:STUDY_DIR/Groom.blend" .local/freeze/run1/mapping.json .local/depth/raster.dll .local/depth/run1
if ($LASTEXITCODE) { throw "Depth replay failed" }
python tools/depth/verify.py .local/depth/run1
```

## Interpretation

- Check each evaluated mesh and active groom digest against the private mapping before sampling. Match the 25 layer keys to layer_id in that mapping. Earth and Haze are set planes and stay outside this anatomy test.
- Rasterise each mesh layer independently at one millimetre per pixel. Test triangle interiors at pixel centres using barycentric depth with both windings. Discard edge-on projections. Project front along +Y and side along −X. Smaller depth is nearer. Sample the 1,433,542 active groom control points separately without interpolating strands or simulating fibre thickness. Combine using the nearest depth across all layers, including the groom.
- Report occupancy and minimum, median and maximum signed depth in millimetres before masking. Private images encode a coarse grayscale visualization with zero background. The output path writes only masked PPM files with the entire horizontal band from world height 400 to 1250 mm covered in opaque blue. No unmasked depth arrays are saved. This deliberately hides much of the body and only applies to this pinned pose. It is unsuitable for use as an animated privacy cover.
- The Rust tests exercise interpolation, overlap, winding, degeneracy, clipping and shared edges. The plot verifier rejected an in-memory one-byte change to the first blue row. Missing inventory, changed digests, cropped coordinates and empty layer projections fail the replay. A stable depth result cannot validate subpixel anatomy, occluded contacts, dynamic poses, materials or a separate Rust port. Compare altered hardware and toolchains separately before changing the pin.
