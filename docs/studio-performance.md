# Browser performance and geometry checks

The comparison uses seed 838865 at full detail in [the standalone editor](../README.md#standalone-studio). The original browser is commit `c5ce338`. The first compressed Rust build is `4621e8a`. All three versions displayed 12,471,853 mesh vertices, 24,886,457 mesh triangles and 457 render subdivisions at 14% body fat and 175.8 cm. The [layer audit](layer-crosswalk.md) records the original and evaluated counts for every visibility control.

## Measured in Edge

These are medians from three new headless Edge 159.0.4402.72 processes per version on one Windows workstation. Each ran at 1536 × 980 over loopback. Timings include two animation frames after the editor reports ready. Network latency on a remote connection, monitor presentation and native startup are outside this test. MB means 1,000,000 bytes.

| Measure | Original browser | First compressed Rust build | Procedural Rust build |
| --- | ---: | ---: | ---: |
| Initial model response bodies | 876.16 MB | 213.79 MB | 124.83 MB |
| Continue to ready | 5,818 ms | 2,535 ms | 2,947 ms |
| WASM linear memory capacity | 1,015.74 MB | 160.76 MB | 144.57 MB |
| Renderer private memory after collection | 1,953.91 MB | 445.22 MB | 348.00 MB |
| Sampled peak renderer private memory | 2,660.79 MB | 545.00 MB | 448.15 MB |
| Body fat change to ready | 301.5 ms | 244 ms | 256 ms |

On loopback, evaluating the geometry adds 412 ms at startup over the first compressed build. To measure the download tradeoff, the same test used Edge's 200 Mbit/s download limit after the page opened. With that limit, the median time to ready **fell from 11,008 to 7,384 ms** and edits **fell from 779.5 to 354.5 ms**. This is a controlled browser test with no added latency. Public network conditions may differ.

The [profiler](../scripts/profile_studio.py) sums encoded body sizes for requests under `/local/`, excluding the web shell, WASM binary and HTTP headers. It samples the isolated browser's renderer processes every 20 ms during opening, then asks the browser for garbage collection and measures private memory. WASM capacity overlaps process memory. Neither number measures GPU allocation. The last row pools 12 commits of the numeric field, cycling through 31%, 17%, 28% and 14% on each run. It includes fetching the selected composition.

## What changed

* The [baker](../apps/studio-bake/src/main.rs) prepares 2,160 fixed meshes and leaves the skin, adipose and both ocular linings editable. It assigns local 16-bit indices within each GPU page, preserving ordered triangle corners. The browser uploads verified pages in bounded batches and discards the decoded staging data. Only a change of detail level reloads the fixed geometry within an open design.
* The [codec](../crates/capture-codec/README.md) works on the exact stored bits for vertices, topology, samples and guides. Across both detail levels, the editable pack, beard bank and 20 additional compositions, the 90 binary streams occupied 1,188,606,730 bytes raw, 544,950,856 bytes in the first compressed build and 239,421,391 bytes with procedural reconstruction. Each stream is decoded and compared with its input during the bake. Initial transfer also benefits from loading one detail level and the requested composition.
* The [native GPU test](../crates/body-render/src/pages/bake/tests.rs) measured geometry buffers with the original uncut groom at 12%. Full decreased from 698,185,620 to 551,616,364 bytes and Viewport from 422,148,516 to 341,980,868 bytes. These totals exclude textures, render targets and driver overhead.
* Rendering runs on demand. Disabled layers and static pages outside the camera frustum are skipped. The full-detail head view skipped 74 of 212 static draw calls. In the seeded browser view, indexed triangles including hair and the garment fell from 27,113,885 in full-body view to 18,829,858 in head view. The original submitted 27,113,885 for either view. Page splitting increases draw calls for a full-body view. All enabled layers load initially and the renderer can still submit covered organs inside the frustum.

## What Rust generates

The [control mesh algorithm](../crates/capture-codec/src/subdivision.rs) uses the original unsubdivided points, edge relationships and face winding. [Topology generation](../crates/capture-codec/src/patches.rs) assigns local vertex IDs in first-use order, shares edge vertices, splits each parent triangle into three quads and preserves the original diagonal flags. The remaining 39 parents span page boundaries. Their ordered triangles stay in the ordinary index stream. Each compressed size below includes all fixed geometry and materials for that layer, including its unmodified meshes.

| Full layer | Source parents | Generated parents | First compressed | Procedural |
| --- | ---: | ---: | ---: | ---: |
| T04 Muscles and tendons | 1,995,366 | 1,995,332 | 91.00 MB | 31.16 MB |
| T05 Heart and vessels | 26,849 | 26,847 | 3.51 MB | 2.17 MB |
| T08 Viscera | 273,401 | 273,398 | 9.21 MB | 2.37 MB |
| Total | 2,295,616 | 2,295,577 | 103.72 MB | 35.69 MB |

This generates 13,773,462 triangles. On the GPU pages, 1,228,710 source control points predict 7,054,303 vertex positions. These counts include duplicates at page boundaries and material seams. Rust reconstructs [normal directions](../crates/capture-codec/src/normals.rs) from surface geometry across both levels. Exact corrections preserve the original packed normals and the original float coordinates at seams, open edges and other exceptions. Full normal data fell from 29.25 to 3.55 MB. The model retains measured positions for anatomy without a verified subdivision rule, including the skeleton.

The [body surface code](../crates/assembly/src/states/surface_replay.rs) uses the rest skin, neighbouring displacements, the 1.4 mm offset and the original thickness rule with its local edge clamp. The [hair code](../crates/assembly/src/states/guide_replay.rs) attaches each strand to the changed triangle and rotates its original shape into the new local frame. Both steps apply exact corrections. The 20 changes above the 12% reference now occupy 38,226,159 bytes combined, down from 251,760,524. These are the saved model's rules and measured settings. They do not establish a general physiological model or arbitrary intermediate fat levels.

## Fidelity

The native GPU check required identical RGBA output for every isolated layer at rest, additional mixed views and composition changes at both detail levels. The [browser check](../scripts/design_browser.py) separately compared 40 protected 1100 × 1200 PNG exports and their control readings against the original browser. All readings agreed. Of the 40 frames, 34 were byte-identical after PNG decoding. Thirteen of 211,200,000 channel values differed by one level out of 255 across the remaining six. This measures agreement with the reference renderer under the tested settings. It cannot establish parity with every Blender solver, material or viewing condition.

## Reproduce locally

Build the original and new studios separately. Start the original on port 8349, the first compressed build on 8350 and the new one on 8348. The Windows browser checks use Edge, Python, Playwright, Pillow and psutil. Capture the original once, then compare the current version against those saved images. Keep captures in the ignored .local directory.

~~~powershell
python scripts/design_browser.py --capture-reference --url http://127.0.0.1:8349/
python scripts/design_browser.py --url http://127.0.0.1:8348/
python scripts/profile_studio.py --url http://127.0.0.1:8349/ --runs 3
python scripts/profile_studio.py --url http://127.0.0.1:8350/ --runs 3
python scripts/profile_studio.py --url http://127.0.0.1:8348/ --runs 3
python scripts/profile_studio.py --url http://127.0.0.1:8350/ --runs 3 --mbps 200
python scripts/profile_studio.py --url http://127.0.0.1:8348/ --runs 3 --mbps 200
~~~

On the source workstation with the [original captures](whole-model.md), run the private native comparison and [independent geometry audit](layer-crosswalk.md#reproduce-the-audit).

~~~powershell
cargo test --locked --release -p human-body-render pages::bake::tests -- --include-ignored --test-threads=1 --nocapture
cargo test --locked --release -p human-assembly composition_recipes -- --include-ignored
cargo test --locked --release -p human-assembly editable::tests -- --include-ignored --test-threads=1
~~~
