# Browser performance and geometry checks

The comparison uses seed 838865 at full detail in [the standalone editor](../README.md#standalone-studio). The baseline is commit `c5ce338`. Both versions displayed 12,471,853 mesh vertices, 24,886,457 mesh triangles and 457 render subdivisions at 14% body fat and 175.8 cm. The [layer audit](layer-crosswalk.md) records the original and evaluated counts for every visibility control.

## Measured in Edge

These are medians from three new headless Edge 159.0.4402.72 processes per version on one Windows workstation. Each ran at 1536 × 980 over loopback. Timings include two animation frames after the editor reports ready. Network latency on a remote connection, monitor presentation and native startup are outside this test. MB means 1,000,000 bytes.

| Measure | Original browser | Rust studio | Reduction |
| --- | ---: | ---: | ---: |
| Initial model response bodies | 876.16 MB | 213.79 MB | 75.6% |
| Continue to ready | 5,818 ms | 2,535 ms | 56.4% |
| WASM linear memory capacity | 1,015.74 MB | 160.76 MB | 84.2% |
| Renderer private memory after collection | 1,953.91 MB | 445.22 MB | 77.2% |
| Sampled peak renderer private memory | 2,660.79 MB | 545.00 MB | 79.5% |
| Body fat change to ready | 301.5 ms | 244 ms | 19.1% |

The [profiler](../scripts/profile_studio.py) sums encoded body sizes for requests under `/local/`, excluding the web shell, WASM binary and HTTP headers. It samples the isolated browser's renderer processes every 20 ms during opening, then asks the browser for garbage collection and measures private memory. WASM capacity overlaps process memory. Neither number measures GPU allocation. The last row pools 12 commits of the numeric field, cycling through 31%, 17%, 28% and 14% on each run. It includes fetching the selected composition.

## What changed

* The [baker](../apps/studio-bake/src/main.rs) prepares 2,160 fixed meshes and leaves the skin, adipose and both ocular linings editable. It assigns local 16-bit indices within each GPU page, preserving ordered triangle corners. The browser uploads verified pages in bounded batches and discards the decoded staging data. Only a change of detail level reloads the fixed geometry within an open design.
* The [codec](../crates/capture-codec/README.md) works on the exact stored bits for vertices, topology, samples and guides. Across both detail levels, the editable pack, beard bank and 20 additional compositions, the 90 binary streams occupied 1,188,606,730 bytes raw and 544,950,856 bytes compressed. This is a 54.2% reduction from compression alone. Each stream is decoded and compared with its input during the bake. Initial transfer also benefits from loading one detail level and the requested composition.
* The [native GPU test](../crates/body-render/src/pages/bake/tests.rs) measured geometry buffers with the original uncut groom at 12%. Full decreased from 698,185,620 to 551,616,364 bytes and Viewport from 422,148,516 to 341,980,868 bytes. These totals exclude textures, render targets and driver overhead.
* Rendering runs on demand. Disabled layers and static pages outside the camera frustum are skipped. The full-detail head view skipped 74 of 212 static draw calls. In the seeded browser view, indexed triangles including hair and the garment fell from 27,113,885 in full-body view to 18,829,858 in head view. The original submitted 27,113,885 for either view. Page splitting increases draw calls for a full-body view. All enabled layers load initially and the renderer can still submit covered organs inside the frustum.

## Fidelity

The native GPU check required identical RGBA output for every isolated layer at rest, additional mixed views and composition changes at both detail levels. The [browser check](../scripts/design_browser.py) separately compared 40 protected 1100 × 1200 PNG exports and their control readings against the original browser. All readings agreed. Of the 40 frames, 34 were byte-identical after PNG decoding. Ten of 211,200,000 channel values differed by one level out of 255 across the remaining six. This measures agreement with the reference renderer under the tested settings. It cannot establish parity with every Blender solver, material or viewing condition.

## Reproduce locally

Build the original and new studios separately. Start the original on port 8349 and the new one on 8348. The Windows browser checks use Edge, Python, Playwright, Pillow and psutil. Capture the original once, then compare the current version against those saved images. Keep captures in the ignored .local directory.

~~~powershell
python scripts/design_browser.py --capture-reference --url http://127.0.0.1:8349/
python scripts/design_browser.py --url http://127.0.0.1:8348/
python scripts/profile_studio.py --url http://127.0.0.1:8349/ --runs 3
python scripts/profile_studio.py --url http://127.0.0.1:8348/ --runs 3
~~~

On the source workstation with the [original captures](whole-model.md), run the private native comparison and [independent geometry audit](layer-crosswalk.md#reproduce-the-audit).

~~~powershell
cargo test --locked --release -p human-body-render pages::bake::tests -- --include-ignored --test-threads=1 --nocapture
cargo test --locked --release -p human-assembly editable::tests -- --include-ignored --test-threads=1
~~~
