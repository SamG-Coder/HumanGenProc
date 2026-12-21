# Browser performance and geometry checks

The comparison uses seed 838865 at full detail in [the standalone editor](../README.md#standalone-studio). The original browser is commit `c5ce338`. The first compressed Rust build is `4621e8a`. The first procedural build is `12852e9`. The surface and material results use `2b64df2`. All four displayed 12,471,853 mesh vertices, 24,886,457 mesh triangles and 457 render subdivisions at 14% body fat and 175.8 cm. The [layer audit](layer-crosswalk.md) records the original and evaluated counts for every visibility control.

## Procedural tissue update

The [shader comparison](procedural-materials.md) used the same seed, browser version, detail and profiler. The normal-calibrated build transferred 98,791,558 model bytes, including the selected composition. Initial full-detail model transfer fell by 5,149,242 bytes relative to the 103,940,800-byte build. The local Windows directory was 153,950,613 bytes including 1,413,040 bytes of WASM. The two detail levels still share 23 files.

| Median across three fresh processes | Loopback | 200 Mbit/s limit |
|---|---:|---:|
| Continue to ready | 3,282 ms | 5,885 ms |
| Body composition change | 323 ms | 341 ms |
| WASM linear memory capacity | 145.03 MB | 145.03 MB |
| Renderer private after collection | 326.40 MB | 430.67 MB |
| Peak sampled renderer private | 407.86 MB | 491.03 MB |

The smaller transfer helped the bandwidth-limited opening. Local opening and edits took longer in these runs than in the earlier measurements below. The timings include the browser and local system load. They are descriptive rather than controlled GPU microbenchmarks.

## Earlier measurements in Edge

These are medians from three new headless Edge 159.0.4402.72 processes per version on one Windows workstation. Each ran at 1536 × 980 over loopback. Timings include two animation frames after the editor reports ready. Network latency on a remote connection, monitor presentation and native startup are outside this test. MB means 1,000,000 bytes.

| Measure | Original browser | First compressed | First procedural | Surfaces and materials |
| --- | ---: | ---: | ---: | ---: |
| Initial model response bodies | 876.16 MB | 213.79 MB | 124.83 MB | 103.94 MB |
| Continue to ready | 5,818 ms | 2,535 ms | 2,947 ms | 3,160 ms |
| WASM linear memory capacity | 1,015.74 MB | 160.76 MB | 144.57 MB | 144.57 MB |
| Renderer private memory after collection | 1,953.91 MB | 445.22 MB | 348.00 MB | 329.39 MB |
| Sampled peak renderer private memory | 2,660.79 MB | 545.00 MB | 448.15 MB | 415.90 MB |
| Body fat change to ready | 301.5 ms | 244 ms | 256 ms | 263 ms |

The new reconstruction adds 213 ms to loopback startup compared with the first procedural build. With the same browser limited to 200 Mbit/s after loading the page, the median time to ready fell from 7,384 to 6,731 ms. The first compressed build took 11,008 ms under that limit. Edits at 200 Mbit/s took 339.5 ms in the current build, 354.5 ms in the first procedural build and 779.5 ms in the first compressed build. These are separate runs with no added latency. Public network conditions and machine load may differ.

The [profiler](../scripts/profile_studio.py) sums encoded body sizes for requests under `/local/`, excluding the web shell, WASM binary and HTTP headers. It samples the isolated browser's renderer processes every 20 ms during opening, then asks the browser for garbage collection and measures private memory. WASM capacity overlaps process memory. Neither number measures GPU allocation. The last row pools 12 commits of the numeric field, cycling through 31%, 17%, 28% and 14% on each run. It includes fetching the selected composition.

## What changed

* The [baker](../apps/studio-bake/src/main.rs) prepares 2,160 fixed meshes and leaves the skin, adipose and both ocular linings editable. It assigns local 16-bit indices within each GPU page, preserving ordered triangle corners. The browser uploads verified pages in bounded batches and discards the decoded staging data. Only a change of detail level reloads the fixed geometry within an open design.
* The [codec](../crates/capture-codec/README.md) works on the exact stored bits for vertices, topology, samples and guides. Across both detail levels, the editable pack, beard bank and 20 additional compositions, the 90 binary streams occupied 1,188,606,730 bytes raw, 544,950,856 bytes in the first compressed build and 239,421,391 bytes with the first procedural build and 158,096,425 bytes in the earlier surfaces and materials package. The latter total counts 23 shared files once and includes 276 bytes of references. The complete private Windows directory fell from 241,284,346 bytes to 159,997,171 bytes, including the server, browser assets, manifests and archive overhead. WASM grew from 1,323,491 to 1,360,254 bytes. Each stream is decoded and compared with its input during the bake. Initial transfer also benefits from loading one detail level and the requested composition.
* The [native GPU test](../crates/body-render/src/pages/bake/tests.rs) measured geometry buffers with the original uncut groom at 12%. Full decreased from 698,185,620 to 551,616,364 bytes and Viewport from 422,148,516 to 341,980,868 bytes. These totals exclude textures, render targets and driver overhead.
* Rendering runs on demand. Disabled layers and static pages outside the camera frustum are skipped. The full-detail head view skipped 74 of 212 static draw calls. In the seeded browser view, indexed triangles including hair and the garment fell from 27,113,885 in full-body view to 18,829,858 in head view. The original submitted 27,113,885 for either view. Page splitting increases draw calls for a full-body view. All enabled layers load initially and the renderer can still submit covered organs inside the frustum.

## What Rust generates

### Bones, skin and materials

| Data | First procedural | Surfaces and materials |
| --- | ---: | ---: |
| All 13 rigid layers, one detail level | 47,439,924 B | 40,279,040 B |
| Editable rest body, including guides | 28,463,947 B | 19,460,034 B |
| Fixed material channels, Full | 10,887,313 B | 6,824,057 B |
| Fixed material channels, Viewport | 3,468,450 B | 2,058,183 B |

The rows overlap. Rigid meshes include material channels, and the package shares identical files between the two levels. Both levels have the same 218 rigid source meshes, including the teeth. The [bone generator](../crates/capture-codec/src/bones.rs) uses the local triangle order and neighbouring surfaces, with corrections for the original vertex bits. It processes 4,472,559 packed vertices. Of 8,143,928 rigid triangles, 5,292,608 recover two of their corners from a prior face. The remaining triangles keep explicit index information. Across all fixed layers, the [shared edge code](../crates/capture-codec/src/surfaces/adjacency.rs) does this for 6,417,271 Full and 8,206,075 Viewport faces.

The [rest surface reconstruction](../crates/assembly/src/editable/generate.rs) uses the skin's rest coordinates, retained irregular topology and signed position corrections. An ordered mask of 1,610 excluded points and 725 rim edges reconstructs the complete 532,372-triangle adipose topology. Two sets of 42 eyelid attachments define the starts of the ocular grids. The comparison covers 407,459 vertices, 813,313 triangles and 806,438 polygon assignments across the four editable meshes.

The [skin texture code](../crates/assembly/src/editable/texture.rs) generates four noise fields and one F1 distance per point. All 673,545 floating-point samples and both sets of 133,099 adipose RGB triples reproduced the source bits. Inputs still include the rest coordinates, response, pulse lag and orbital mask. The [fixed materials](../crates/capture-codec/src/materials.rs) use ivory or a profile, evaluated colour coordinate and exact corrections. They reconstruct 12,602,968 Full and 6,737,676 Viewport samples. Each level retains 42,018 other samples directly. These fixed surfaces lack the original shader coordinates after draw splitting.

### Subdivision and body composition

The [control mesh algorithm](../crates/capture-codec/src/subdivision.rs) uses the original unsubdivided points, edge relationships and face winding. [Topology generation](../crates/capture-codec/src/patches.rs) assigns local vertex IDs in first-use order, shares edge vertices, splits each parent triangle into three quads and preserves the original diagonal flags. The remaining 39 parents span page boundaries. Their ordered triangles stay in the ordinary index stream. Each compressed size below includes all fixed geometry and materials for that layer, including its unmodified meshes.

| Full layer | Source parents | Generated parents | First compressed | First procedural | Surfaces and materials |
| --- | ---: | ---: | ---: | ---: | ---: |
| T04 Muscles and tendons | 1,995,366 | 1,995,332 | 91.00 MB | 31.16 MB | 27.91 MB |
| T05 Heart and vessels | 26,849 | 26,847 | 3.51 MB | 2.17 MB | 2.01 MB |
| T08 Viscera | 273,401 | 273,398 | 9.21 MB | 2.37 MB | 2.21 MB |
| Total | 2,295,616 | 2,295,577 | 103.72 MB | 35.69 MB | 32.12 MB |

This generates 13,773,462 triangles. On the GPU pages, 1,228,710 source control points predict 7,054,303 vertex positions. These counts include duplicates at page boundaries and material seams. Rust reconstructs [normal directions](../crates/capture-codec/src/normals.rs) from surface geometry across both levels. Exact corrections preserve the original packed normals and the original float coordinates at seams, open edges and other exceptions. Full normal data fell from 29.25 to 3.55 MB.

The [body surface code](../crates/assembly/src/states/surface_replay.rs) uses the rest skin, neighbouring displacements, the 1.4 mm offset and the original thickness rule with its local edge clamp. The [hair code](../crates/assembly/src/states/guide_replay.rs) attaches each strand to the changed triangle and rotates its original shape into the new local frame. Both steps apply exact corrections. The 20 changes above the 12% reference now occupy 38,226,159 bytes combined, down from 251,760,524. These are the saved model's rules and measured settings. They do not establish a general physiological model or arbitrary intermediate fat levels.

## Fidelity

The [source audit](../scripts/audit_studio_sources.py) re-extracted nine files with BlenderCLI, including evaluated meshes and both sets of tissue samples. All hashes and the original scene digest matched. The independent [layer audit](layer-crosswalk.md#reproduce-the-audit) verified both raw bakes. The compressed baker checked every output byte against those inputs. Both levels restored all 331 fixed draw pages and the original 59,703,130-byte rest stream. The skin shader test separately measured a maximum absolute RGB component error of 1.20e-7 or less across both Blender settings, and zero roughness error.

The native GPU check required identical RGBA output for every isolated layer at rest, additional mixed views and composition changes at both detail levels. The [browser check](../scripts/design_browser.py) separately compared 40 protected 1100 × 1200 PNG exports and their control readings against the original browser. All readings agreed. Of the 40 frames, 35 were byte-identical after PNG decoding in the installed build. Thirteen of 211,200,000 channel values differed by one level out of 255 across five frames. An earlier pass had twelve such differences across seven frames. All 26 isolated layers matched exactly. This measures agreement with the reference renderer under the tested settings. It cannot establish parity with every Blender solver, material or viewing condition.

## Reproduce locally

Build the studios in separate directories. Start the original on port 8349, the first compressed build on 8350, the first procedural build on 8351 and the current one on 8348. The Windows browser checks use Edge, Python, Playwright, Pillow and psutil. Capture the original once, then compare the current version against those saved images. Keep captures in the ignored .local directory.

~~~powershell
python scripts/design_browser.py --capture-reference --url http://127.0.0.1:8349/
python scripts/design_browser.py --url http://127.0.0.1:8348/
python scripts/profile_studio.py --url http://127.0.0.1:8349/ --runs 3
python scripts/profile_studio.py --url http://127.0.0.1:8350/ --runs 3
python scripts/profile_studio.py --url http://127.0.0.1:8351/ --runs 3
python scripts/profile_studio.py --url http://127.0.0.1:8348/ --runs 3
python scripts/profile_studio.py --url http://127.0.0.1:8350/ --runs 3 --mbps 200
python scripts/profile_studio.py --url http://127.0.0.1:8351/ --runs 3 --mbps 200
python scripts/profile_studio.py --url http://127.0.0.1:8348/ --runs 3 --mbps 200
~~~

On the source workstation with the [original captures](whole-model.md), run the private native comparison and [independent geometry audit](layer-crosswalk.md#reproduce-the-audit).

~~~powershell
cargo test --locked --release -p human-skin -- --include-ignored --nocapture
cargo test --locked --release -p human-body-render pages::bake::tests -- --include-ignored --test-threads=1 --nocapture
cargo test --locked --release -p human-assembly composition_recipes -- --include-ignored
cargo test --locked --release -p human-assembly editable::tests -- --include-ignored --test-threads=1
~~~
