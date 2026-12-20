# Anatomy levels of detail

Full is the default. Viewport uses the original evaluated Blender viewport meshes. Both levels retain all 2,164 meshes, 25 anatomy layers and 22 hair regions. The level changes the subdivision of 457 surfaces. It leaves the skin, guide density, output resolution, multisampling, shading and mandatory opaque shorts unchanged.

| Level | Anatomy vertices | Anatomy triangles | Fixed GPU pages | Total geometry bytes |
| --- | ---: | ---: | ---: | ---: |
| Full | 12,471,853 | 24,886,457 | 212 | 551,616,364 |
| Viewport | 6,730,790 | 13,408,377 | 119 | 341,980,868 |

These [measured buffer totals](studio-performance.md) include the fitted shorts and all 204,380 active guides at 12% body fat with no trims. Viewport saves 209,635,496 bytes (38.0%). The figures exclude textures, staging buffers, driver overhead and CPU memory.

## Selecting a level

In the studio select a detail level from the viewport controls. Rust [loads and verifies](../crates/host/src/studio/pack.rs) the manifest for that level, streams the corresponding baked chunks and applies the current design. See the [per-layer comparison](layer-crosswalk.md) for the affected surfaces. A seed or body composition change reuses the current static buffers.

### Original assembly and native reference

Load the verified assembly and apply the chosen pose before selecting the geometry. For Full, import all 457 [render subdivisions](../tools/quality_mesh/README.md) with the corresponding pose supplement where required. For Viewport, keep the [base assembly](../tools/assembly/README.md). Both levels require sampled skin and base tissue materials. Full also requires the render tissue stream.

Pass the corresponding `Lod` to `Renderer::web_with_lod` or `Renderer::native_with_lod`. These constructors reject mismatched topology totals, partial upgrades and missing material streams before GPU upload. The importer verifies the source hashes. Switching levels requires a fresh assembly because applying subdivisions replaces the base surfaces in memory. Neither path edits the source files. The original low-level constructors remain available for existing clients and diagnostic tests.

## Verification

Run `cargo test --release -p human-body-render lod_ -- --include-ignored --nocapture` with the private assembly, material samples, render supplement and a GPU adapter. For the baked path use the [native GPU comparison](studio-performance.md#reproduce-locally). The original native test counts uploaded triangles and compares geometry bytes. With all layers visible and again with every layer hidden, it checks a 12 by 11 pixel rectangle inside the cover for opaque charcoal fabric at both levels. This test covers the front rest view at 480 by 800. Browser and moving-camera validation are separate.
