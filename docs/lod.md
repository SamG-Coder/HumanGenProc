# Anatomy levels of detail

Full is the default. Viewport uses the original evaluated Blender viewport meshes. Both levels retain all 2,164 meshes, 25 anatomy layers and 22 hair regions. The level changes the subdivision of 457 surfaces. It leaves the skin, guide density, output resolution, multisampling, shading and mandatory opaque shorts unchanged.

| Level | Anatomy vertices | Anatomy triangles | Resident vertex and index bytes |
| --- | ---: | ---: | ---: |
| Full | 12,471,853 | 24,886,457 | 697,586,820 |
| Viewport | 6,730,790 | 13,408,377 | 421,549,716 |

Historical buffer sizes measured before replacing the box with fitted shorts in the native release renderer at the pinned rest state. Buffer sizes include the original box and all 204,380 active guides, which form 2,458,324 ribbon triangles at either level. Viewport saves 276,037,104 bytes (39.6%) in these buffers. The figures exclude textures, staging buffers, driver overhead and CPU memory. They do not measure frame rate.

## Selecting a level

Load the verified assembly and apply the chosen pose before selecting the geometry. For Full, import all 457 [render subdivisions](../tools/quality_mesh/README.md) with the corresponding pose supplement where required. For Viewport, keep the [base assembly](../tools/assembly/README.md). Both levels require sampled skin and base tissue materials. Full also requires the render tissue stream.

Pass the corresponding `Lod` to `Renderer::web_with_lod` or `Renderer::native_with_lod`. These constructors reject mismatched topology totals, partial upgrades and missing material streams before GPU upload. The importer verifies the source hashes. Switching levels requires a fresh assembly because applying subdivisions replaces the base surfaces in memory. Neither path edits the source files. The original low-level constructors remain available for existing clients and diagnostic tests.

## Verification

Run `cargo test --release -p human-body-render lod_ -- --include-ignored --nocapture` with the private assembly, material samples, render supplement and a GPU adapter. The native test counts uploaded triangles and compares geometry bytes. With all layers visible and again with every layer hidden, it checks a 12 by 11 pixel rectangle inside the cover for opaque charcoal fabric at both levels. This test covers the front rest view at 480 by 800. Browser and moving-camera validation are separate.
