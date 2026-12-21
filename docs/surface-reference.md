# Blender surface reference

The protected browser comparison uses the same rest assembly, materials, lighting, camera, garment and renderer on both sides. Revision 2 supplies independently verified normals and limbal opacity for the reference. Keep the original revision 1 browser captures separate. The picture comparison measures changes in the real-time renderer. It cannot establish a Cycles match.

## Rebuild the private reference

Start with a verified local assembly, render supplement, 20 composition files, the original private source pack and the compiled studio tools and web package. Use fresh destinations. The scene is opened read-only with embedded scripts disabled. Measurements stay under `.local`.

~~~powershell
$scene = "$env:STUDY_DIR/Groom.blend"
& $env:BLENDERCLI_EXE tools/assembly/extract_normals.py $scene .local/fields-audit/normals.bin
& $env:BLENDERCLI_EXE tools/assembly/extract_dynamic_normals.py $scene .local/fields-audit/dynamic.bin
& $env:BLENDERCLI_EXE tools/assembly/extract_limbus.py $scene
& $env:BLENDERCLI_EXE tools/assembly/audit_limbus.py $scene
$bake = "target/release/human-studio-bake.exe"
& $bake --compile-fields .local/runtime/model.hgp .local/fields-audit .local/reference.hgf
& $bake .local/runtime/model.hgp .local/rust-current-audit --raw --legacy
& $bake .local/runtime/model.hgp .local/oracle-raw --raw --surface-fields .local/reference.hgf
& $bake .local/runtime/model.hgp .local/shading-ref --surface-fields .local/reference.hgf
$env:HGP_BAKE_DIR = "$PWD/.local/oracle-raw/bake"
cargo test --release -p human-body-render all_composition_normals -- --ignored
python scripts/audit_surface_fields.py --before .local/rust-current-audit/bake --after .local/oracle-raw/bake
python scripts/layer_crosswalk.py --bake .local/oracle-raw/bake
~~~

The before directory is a raw revision 1 bake from the same pack. Neither floats nor private recipes belong in Git. Exact matching uses the pinned Blender build and the ordered point, face, triangle, material and composition records. The reference bake also rejects unrecognized manifests and chunks.

## Numerical checks

Rust reconstructs polygon boundaries, evaluates Newell normals in the authored millimetre frame and weights each corner by angle. Triangulation diagonals never contribute an extra corner. A zero-area face keeps its angle weight and the source evaluator's positive Z direction, which is positive Y in the renderer. This matters at coincident spinal points. The four live meshes use the corresponding state from 12% through 32%. Smooth loop normals are checked for shared values. Flat fitting boxes remain excluded from shading. Render-level overrides keep the 457 original evaluated normal sets.

For the two eyes Rust traces radial intersections with the sclera before the bulbar shell is fitted. The arc length divided by the original median edge length controls opacity. An independent BlenderCLI check verifies 24,576 rays and all 25,088 floating point values against the saved node attribute.

| Check | Reference result |
|---|---:|
| Full packed fixed vertices | 12,644,986 matched |
| Viewport packed fixed vertices | 6,779,694 matched |
| Editable points across 21 compositions | 8,556,639 matched |
| Fixed normal components needing a correction on the base geometry | 60,287 |
| Editable normal components needing a correction across all settings | 2,904 |
| Opacity values needing a correction | 5 of 25,088, one step each |
| Compressed calibration program | 239,977 bytes |

The audit compares the final three signed bytes, including duplicate page and seam vertices. It checks the remaining bytes independently. Positions, indices, material classes and RGB stayed fixed. The original median ring estimate differed at 3,249 eye-surface points. Of 4,072,160 rigid vertices, 11,398 originally deviated over five degrees from Blender and five deviated over ninety degrees. None exceed five degrees in the reference. Eleven Full and 26 Viewport points have a zero vector from Blender. They participate in packed comparisons and are excluded from angles.
