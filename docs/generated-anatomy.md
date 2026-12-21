# Generating anatomy in the browser

The smallest verified experiment on `dd0e9fd` transfers **52,376,431 bytes of model files** on a fresh Full visit. The application transfers another **2,119,837 bytes**, including **48,476 bytes of archived rig axes**. The strict zero-model audit still fails. Leaving out those axes, counting cached loads or deferring the anatomy until a layer is selected would misrepresent the result.

The calibrated reference remains the faster option. The experimental builds generate increasingly expensive surfaces synchronously on the browser thread. Large generations can leave the editor unresponsive during opening and detail changes.

## Fresh-visit measurements

All four packages use the same head registration, a private PSN 511 source and seed 838865. Each presents all 26 layers, 2,164 meshes, 12,471,853 vertices, 24,886,457 mesh triangles, 457 render upgrades and the 22 groom regions. The initial render submits 27,113,885 triangles including generated draw geometry such as hair. The GPU geometry allocation stayed at 543,466,108 bytes.

| Rust host | Model files | Application | Combined | Median to first frame | Wasm capacity |
| --- | ---: | ---: | ---: | ---: | ---: |
| Calibrated reference with head fit | 91,634,023 B | 1,516,543 B | 93,150,566 B | 2,455 ms | 142,868,480 B |
| `generated` | 74,048,776 B | 1,894,747 B | 75,943,523 B | 3,494 ms | 167,378,944 B |
| `generated-bones` | 62,650,292 B | 2,110,424 B | 64,760,716 B | 12,788 ms | 227,409,920 B |
| `generated-spine` | 52,376,431 B | 2,119,837 B | 54,496,268 B | 26,122 ms | 227,409,920 B |

These are encoded response bodies excluding HTTP headers. Times are medians of three new local Edge processes per build, from Continue to the first displayed frame. Capacity measures WebAssembly linear memory. Renderer private memory and GPU allocations are measured independently. The [earlier baseline](studio-performance.md#integrated-build-at-cfa140a) used the previous head alignment and 91,515,542 model bytes. Builds were measured as the stages landed, with the compact Cargo profile for the eight-layer build. These timings describe the tested machine and builds. Other hardware and networks can change the tradeoff.

## What runs in Rust

- `generated` constructs both feet, both hands and the thorax. Rest hair, lashes, brows and the optional beard follow the skin. The 21 composition settings still use private surface inputs.
- `generated-bones` also constructs the arms, shoulder girdle, hyoid and 32 teeth. The jaw and offline GLB export share one [rig table](rig-export.md).
- `generated-spine` adds all 26 spinal meshes. The [generator](../crates/body-render/src/pages/bake/generated.rs) processes the original 32 MiB batches in the correct order, preserving local indices, polygon groups and draw order. Across eight complete layers it constructs **200 meshes with 2,813,336 vertices and 5,626,092 triangles**. Ten static files and the captured beard bank are absent from the network requests. The private bake retains the static files for independent comparisons.

The [tube generator](../crates/procedural/src/sweep.rs) can reconstruct 217 source curves for vessels and nerves with explicit controls. The separate Edge experiment used 56,748 bytes of controls or 64,704 bytes including registration. Browser registration matched 341,268 fitted positions and 669,904 ordered triangles. The final weighting and armature comparison ran offline. The main studio still loads the corresponding tissue layers and takes no credit for this prototype.

## Head and comparison checks

The optional `--fit-head` stage fits the neural and scalp tissues to the existing cranium. The registered reference and the pre-fit build share the original 532,482-vertex cranium. The recalculated tissue fit is a reconstruction. It does not establish anatomy measured from the individual.

The [head audit](../scripts/head_registration.py) compared six directions per mask. All six isolated cranium views and all six skeleton views of the registered reference matched the original pixel for pixel. The extended generator retained all six isolated cranium views exactly. Its six wider skeleton views differed under the strict pixel test. These views include independently regenerated teeth, shoulder, rib and spine geometry. The audit reports the groups separately and fails if either changes. The scalp visibility check passed at all 21 compositions.

The [79-view comparison](../scripts/visual_match.py) checks registered builds against a separately baked, pinned Full reference. It includes individual layers, close-ups, detail changes and edits. The eight-layer build passed with 56 pixel-identical views, minimum masked SSIM 0.999988, maximum channel difference 23 of 255 and worst local tile mean 0.090. In the full-body export, 48 of 177,828 foreground pixels changed, by at most six channel levels. The comparison measures agreement with the renderer reference. It cannot establish equivalence to a physical scan or Blender Cycles.

Both detail levels also passed the private GPU layout comparison. Triangle order and packed material bytes matched, the largest position difference was 0.000471 mm and each generated layer met the packed normal limits. The spine's maximum position difference was 0.0002414 mm. Failure after a partial upload rolls back the layer so it can be retried.

## Remaining model files

| Request group | Fresh response bytes |
| --- | ---: |
| Muscles and tendons | 22,864,902 |
| Neural and sensory tissues | 6,101,944 |
| Original cranium | 5,188,125 |
| Shared manifest, editable surfaces and initial composition | 4,741,298 |
| Thigh, knee and leg | 3,659,114 |
| Heart and vessels | 1,818,952 |
| Viscera | 1,706,741 |
| Middle ear | 1,408,427 |
| Pelvic girdle | 1,086,197 |
| Face | 1,061,028 |
| Fascia and coverings | 971,228 |
| Joint tissues | 961,932 |
| Lymphatic system | 502,612 |
| Bulbar surfaces | 155,298 |
| Cartilage | 148,633 |
| **Total** | **52,376,431** |

A separate 31% then 14% composition replay fetched 2,216,162 bytes. The returned image matched the initial display. The middle-ear reconstruction misses the normal limit using the rounded rig and the patella still exceeds the position limit. Both groups keep their source pages. Large muscles still need the original coarse forms even when the fine subdivision runs in code.

## Reproduce locally

Use the [standalone prerequisites](../README.md#standalone-studio), [compiled material controls](procedural-materials.md#compile-material-controls) and [reference field file](surface-reference.md). The geometry and these private inputs stay outside Git. Use new directories for the bakes. Start with the standard bindings in `apps/web/pkg` and install the standard package before building experimental bindings.

~~~powershell
cargo build --release --locked -p human-studio-server -p human-studio-bake
$bake = "target/release/human-studio-bake.exe"
& $bake .local/material-controls.hgp .local/registered --calibrate-normals .local/reference.hgf --fit-head
& $bake .local/material-controls.hgp .local/experiment --generated --calibrate-normals .local/reference.hgf --fit-head
cargo build --locked --profile web-procedural --target wasm32-unknown-unknown -p human-host --lib --features generated-spine
wasm-bindgen --remove-name-section --remove-producers-section --target web --out-dir apps/web/pkg target/wasm32-unknown-unknown/web-procedural/human_host.wasm
& $bake --web-only .local/experiment --generated
~~~

The two packages can run together on separate loopback ports. Start each server from its package directory or use its explicit path. The commands below assume the registered reference on port 8386 and the experiment on 8393. Use the matching `--generated`, `--generated-bones` or `--generated-spine` measurement option for the selected Rust feature.

~~~powershell
python scripts/zero_download.py --url http://127.0.0.1:8393/ --measure --generated-spine
python scripts/profile_studio.py --url http://127.0.0.1:8393/ --runs 3
python scripts/visual_match.py .local/registered-views --url http://127.0.0.1:8386/ --fitted
python scripts/visual_match.py .local/experiment-views --url http://127.0.0.1:8393/ --fitted --against .local/registered-views --enforce
cargo test --release --locked -p human-procedural -- --include-ignored --test-threads=1
cargo test --release --locked -p human-body-render --features generated-spine bake::generated:: -- --include-ignored --test-threads=1
~~~

The private Rust comparisons require the original `.local/assembly` and [calibrated raw pages](procedural-materials.md#build-and-compare) at `.local/calibrated-raw/bake`. The default [zero-download audit](../scripts/zero_download.py) blocks all network access after the application shell and checks for embedded tables. Run it separately without `--measure` to test the outstanding goal.

~~~powershell
python scripts/zero_download.py --url http://127.0.0.1:8393/
~~~
