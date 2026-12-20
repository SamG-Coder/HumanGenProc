# Jaw and chin benchmark

This fixture tests a single static trim on evaluated Blender guide points. It requires access to the local study and the BlenderCLI build used to save it. Run from the repository root, replacing the executable and blend file paths.

```powershell
& /path/to/blender.exe --background --factory-startup --disable-autoexec --python-exit-code 1 --python tools/blender/extract_chin.py -- /path/to/Groom.blend
if ($LASTEXITCODE) { throw "Extraction failed" }
python tools/blender/chin_oracle.py
python -m unittest discover -s tools/blender
```

The background process checks the source SHA-256 before and after evaluation and never saves the scene. At frame 240 it checks that the saved jaw region is empty, changes only its Amount control to 100% in memory and evaluates the skin and guides together. It retains the connected skin component inside the anchor bounds plus a 10 mm margin. It rejects out-of-crop vertices, missing or reordered anchor triangles, invalid weights and root residuals above 0.001 mm.

The ignored local outputs are derived data. Keep them off public branches. Do not expose the repository root through a web server.

- `.local/chin.json` stores indexed triangles, evaluated positions and ordered barycentric anchors. IDs are evaluated curve indices at full density on this frozen source. Positions use (x, z, −y) / 1000 in metres. The original floating-point root positions and weights are preserved without snapping.
- `.local/oracle.json` stores each guide's initial length, expected length and expected final tip after a 3 mm cap. Python computes cumulative polyline distances and locates the cut segment by binary search independently of Rust. This compares guide geometry only. It does not measure rendered spline lengths, shading or movement.

## Local observation

Two independent extractions with Blender 5.4.0 Alpha build `229115bf9278` produced matching hashes. Cross-platform numeric changes may still require tolerance-based comparisons.

| Evidence | Value |
|---|---|
| Source SHA-256 | `1fb2fa41a069888b3f5f429379d7bd1f6a44af9ea51fe9ce07330ed692ed4730` |
| Patch SHA-256 | `841e56e589974c88563634cba50a5cbd3449f94d246fc76b44d28e27625ce9c6` |
| Oracle SHA-256 | `dd6e5a8eb3b53e66d21953f9ad67f8b72415876db8fdd7248ac02c6dae7e0d06` |
| Skin patch | 7,997 vertices and 15,671 triangles |
| Ordered anchor matches | 2,636 of 2,636 |
| Root residuals, median / p99 / maximum | 0.00003959 / 0.00013733 / 0.00017819 mm |
| Guide points | 18,452 |
| Shortened / unchanged guides | 1,946 / 690 |
| Total length before / after | 9.856455689 / 6.846113872 m |
