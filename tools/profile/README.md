# Checking a side profile against Groom.blend

Run after the private assembly, body fat and render mesh exports. The Rust probe uses the same assembly loader, fat replay and subdivision supplement as Studio. The second step uses an independent Blender evaluation at frame 240, REST, 17% and double precision world transforms. It requires identical triangle order and less than or equal to 0.001 mm maximum vertex distance. Keep all geometry under the ignored local directory.

Run in PowerShell from the project root using the trusted BlenderCLI and study directory described in [the reference setup](../reference/README.md).

```powershell
New-Item -Force -ItemType Directory .local/profile | Out-Null
cargo build --release --locked -p human-assembly
if ($LASTEXITCODE) { throw "Importer build failed" }
rustc --edition 2024 -L dependency=target/release/deps --extern human_assembly=target/release/libhuman_assembly.rlib tools/profile/import.rs -o .local/profile/import.exe
if ($LASTEXITCODE) { throw "Probe build failed" }
& .local/profile/import.exe
if ($LASTEXITCODE) { throw "Studio import failed" }
& $env:BLENDERCLI_EXE tools/profile/compare.py "$env:STUDY_DIR/Groom.blend"
if ($LASTEXITCODE) { throw "Profile comparison failed" }
```

| Object | Vertices | Triangles | Largest distance in mm | Largest side projection difference in mm |
|---|---:|---:|---:|---:|
| Cranium | 532,482 | 1,065,152 | 0.0000593 | 0.0000592 |
| Mandible | 108,041 | 216,130 | 0.0001827 | 0.0001827 |
| Outer skin | 134,709 | 268,845 | 0.0000607 | 0.0000596 |

Studio maps Blender millimetres to metres along (X, Z, -Y). At yaw +90 degrees and pitch zero, screen right and up are Blender +Y and +Z. At 1,640 mm elevation the anterior to posterior span is 179.371 mm for the cranium and 219.642 mm for the skin. These projected extrema can occur at different lateral positions. Their difference includes all tissues and cannot establish local fat thickness. The profile is present in the study geometry. This test does not validate anatomical reconstruction, browser layout, lighting or shading.
