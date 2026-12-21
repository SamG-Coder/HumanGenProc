# HumanGenProc model to Rust crosswalk

The reference is **Groom.blend, REST, frame 240, 12% body fat**. The [frozen scene](../tools/reference/README.md) contains 2,164 anatomy objects and 22 groom regions. The renderer exposes 26 visibility bits. Bits 0–24 select anatomy collections, bit 25 selects the groom, and the fitted boxer briefs always provide coverage.

**The bake preserves the geometry drawn by the existing Rust renderer.** For each detail level the audit recovers the ordered XYZ bits of every static triangle corner from the bake and compares them with the evaluated exports after the same axis and unit conversion. It checks the editable arrays separately. The authored scene still supplies geometry, weights, attributes and control data. A matching bake cannot recover arbitrary modifier graphs, original floats in millimetres or Cycles shading.

## From Blender objects to GPU data

1. [Assembly extraction](../tools/assembly/export.py) evaluates the viewport and records world-space millimetres, local triangle indices, original polygon IDs, slots and active guides. [Rust import](../crates/assembly/src/lib.rs) checks the pinned revision and converts positions to metres as (X, Z, −Y) ÷ 1,000. Keep mesh order and exact names for joins. Only the tables collapse whitespace.
2. For Full, [quality::apply_reader](../crates/assembly/src/quality.rs) replaces 457 records by index with the [render supplement](../tools/quality_mesh/README.md). These are render-only level-one Catmull-Clark subdivisions. Viewport keeps the measured base. Switching levels preserves skin and guide count.
3. The [Rust baker](../apps/studio-bake/src/main.rs) and [page writer](../crates/body-render/src/pages/bake/writer.rs) reuse [surfaces and prepare](../crates/body-render/src/pages.rs). Each static draw carries 24-byte vertices and local u16 indices. Page boundaries can duplicate vertices, and material seams can split a vertex. Normals, colours and material parameters use the existing packed representation. Each file belongs to a single layer.
4. The [editable pack](../crates/assembly/src/editable.rs) keeps all mesh descriptors, the four composition meshes, the evaluated groom with anchors and radii, and sampled skin and tissue fields for the editable meshes. [Presets::stage](../crates/assembly/src/states.rs) replaces positions for a selected rest composition. [Body](../crates/host/src/body.rs) updates the affected surfaces and groom. The original anatomy files remain private source data.

### Procedural reconstruction

The tables below describe decoded geometry. The portable package now generates the subdivision topology and positions for 2,295,577 source triangles in T04, T05 and T08. Normal generation runs on all fixed layers. The rigid layers now use neighbouring triangles and exact position corrections. The four editable surfaces and attached guides use separate reconstruction equations. Rust also evaluates skin noise, pore distances, adipose colours and the fixed tissue ramp profiles. See [per-layer sizes and coverage](studio-performance.md#what-rust-generates). The baker compares every regenerated page byte with the raw renderer input, then checks all 20 generated body changes against their original digests. The independent raw audit remains unchanged.

### Authored versus evaluated

BlenderCLI 5.4.0 Alpha reads each object's original mesh, then its dependency graph result. The table lists every object whose counts changed and totals across **all** anatomy objects. Authored triangles count Blender loop triangles before modifiers. Matching counts alone say nothing about movement or changed diagonals. The two set dressing planes, lights, camera, armature and helpers are outside this inventory.

<!-- begin authored -->

| Layer | Authored V | Polygons | Authored T | Viewport V | Polygons | Viewport T |
| --- | --- | --- | --- | --- | --- | --- |
| T02 | 67,496 | 135,000 | 135,000 | 266,198 | 531,635 | 532,372 |
| T09 | 144,958 | 289,844 | 289,844 | 134,709 | 268,755 | 268,845 |
| All 25 | 6,542,337 | 10,926,785 | 13,032,004 | 6,730,790 | 11,302,331 | 13,408,377 |

<!-- end authored -->

### All visibility bits

V means vertices and T means triangles. View means evaluated viewport. The Upgrades column counts replaced meshes. File numbers are zero-based suffixes of each level's raw chunk files. “edit” means the geometry stays in the editable pack. “live” means Rust generates the ribbons. Unused V counts evaluated vertex IDs absent from every triangle in that layer, equal at both levels. The six unused T02 vertices remain in the editable arrays. The 112 other unused vertices remain in the original evaluated data. No triangle depends on them.

<!-- begin layers -->

| Bit | Layer | Binding | Meshes | View V | View T | Upgrades | Full V | Full T | Unused V | View file | Full file |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | Arm and forearm | rigid | 6 | 264,752 | 529,480 | 0 | 264,752 | 529,480 | 0 | 0 | 0 |
| 1 | Cranium | rigid | 1 | 532,482 | 1,065,152 | 0 | 532,482 | 1,065,152 | 0 | 1–2 | 1–2 |
| 2 | Dentition | rigid | 32 | 345,861 | 691,594 | 0 | 345,861 | 691,594 | 0 | 3 | 3 |
| 3 | Face | rigid | 1 | 108,041 | 216,130 | 0 | 108,041 | 216,130 | 0 | 4 | 4 |
| 4 | Foot | rigid | 52 | 674,424 | 1,348,640 | 0 | 674,424 | 1,348,640 | 0 | 5–6 | 5–6 |
| 5 | Hand | rigid | 54 | 246,636 | 493,056 | 0 | 246,636 | 493,056 | 0 | 7 | 7 |
| 6 | Hyoid bone | rigid | 1 | 22,005 | 44,006 | 0 | 22,005 | 44,006 | 0 | 8 | 8 |
| 7 | Middle ear | rigid | 6 | 105,008 | 210,000 | 0 | 105,008 | 210,000 | 0 | 9 | 9 |
| 8 | Pelvic girdle | rigid | 2 | 98,682 | 197,364 | 0 | 98,682 | 197,364 | 0 | 10 | 10 |
| 9 | Shoulder girdle | rigid | 4 | 262,026 | 524,036 | 0 | 262,026 | 524,036 | 0 | 11 | 11 |
| 10 | Spine | rigid | 26 | 706,168 | 1,412,452 | 0 | 706,168 | 1,412,452 | 0 | 12–13 | 12–13 |
| 11 | T01 Cartilage | weighted | 31 | 13,514 | 26,912 | 0 | 13,514 | 26,912 | 1 | 14 | 14 |
| 12 | T02 Adipose | weighted | 1 | 266,198 | 532,372 | 0 | 266,198 | 532,372 | 6 | edit | edit |
| 13 | T03 Joint tissues | weighted | 409 | 85,778 | 159,930 | 0 | 85,778 | 159,930 | 10 | 15 | 15 |
| 14 | T04 Muscles and tendons | weighted | 615 | 1,067,517 | 2,131,902 | 374 | 6,056,127 | 12,108,732 | 10 | 16–18 | 16–29 |
| 15 | T05 Heart and vessels | weighted | 127 | 204,167 | 402,208 | 8 | 271,583 | 536,453 | 2 | 19 | 30 |
| 16 | T06 Lymphatic | weighted | 157 | 63,810 | 125,008 | 0 | 63,810 | 125,008 | 0 | 20 | 31 |
| 17 | T07 Neural and sensory | 20 helper + 425 weighted | 445 | 568,169 | 1,122,052 | 0 | 568,169 | 1,122,052 | 38 | 21–22 | 32–33 |
| 18 | T08 Viscera | weighted | 100 | 142,927 | 281,634 | 75 | 827,964 | 1,648,639 | 47 | 23 | 34–35 |
| 19 | T09 Skin | weighted | 1 | 134,709 | 268,845 | 0 | 134,709 | 268,845 | 0 | edit | edit |
| 20 | T10 Fascia and coverings | weighted | 56 | 80,201 | 152,338 | 0 | 80,201 | 152,338 | 4 | 24 | 36 |
| 21 | T11 Ocular lining estimates | indirect | 2 | 6,552 | 12,096 | 0 | 6,552 | 12,096 | 0 | edit | edit |
| 22 | T12 Bulbar surface estimates | helper | 2 | 25,088 | 49,152 | 0 | 25,088 | 49,152 | 0 | 25 | 37 |
| 23 | Thigh knee and leg | rigid | 8 | 414,611 | 829,190 | 0 | 414,611 | 829,190 | 0 | 26 | 38 |
| 24 | Thorax | rigid | 25 | 291,464 | 582,828 | 0 | 291,464 | 582,828 | 0 | 27 | 39 |
| 25 | Hair | skin anchors | 0 | — | — | — | — | — | — | live | live |
|  | Anatomy total |  | 2,164 | 6,730,790 | 13,408,377 | 457 | 12,471,853 | 24,886,457 | 118 |  |  |

<!-- end layers -->

### What must survive a one-to-one port

The [rig census](../tools/rig/README.md) records 218 rigid attachments, 1,922 weighted meshes, 22 helper parents and two indirect bindings. These describe the Blender scene. A static page only needs the evaluated result for this pose. Rebuilding the source behaviour in Rust would also need the inputs below. The [feature register](../research/features.csv) and [slot mapping](../tools/mapping/README.md) identify their sources.

| Bit or layer | Source dependency and conversion requirement | Check or unresolved boundary |
| --- | --- | --- |
| 0 Arm and forearm, 9 Shoulder girdle | Keep each bilateral rigid mesh, parent transform and original bone axes. | Compare girdle and arm transforms independently. |
| 1 Cranium, 3 Face, 6 Hyoid bone | The cranium is one shared surface for 21 inventory slots. Face is the mandible. Hyoid has its own rigid parent. | Preserve the shared cranium once. Region markers give no surface segmentation. Jaw and hyoid travel do not establish lip opening. |
| 2 Dentition, 7 Middle ear | Preserve all 32 separate tooth and six ossicle bindings. | Teeth are separate from the 186 skeletal meshes that represent 206 bone slots. |
| 4 Foot, 5 Hand | Preserve small rigid elements, side and individual parent IDs. | Shared upstream joints cannot replace the mesh identities. |
| 8 Pelvic girdle, 10 Spine, 24 Thorax | Retain bilateral hips, vertebral chain and rib attachments. | A shared parent can drive distinct surfaces. No lung mechanics follow from rib motion. |
| 23 Thigh knee and leg | Keep patellae, femora and lower leg surfaces and parent offsets. | The saved knee controls and patella tracks remain separate reference evidence. |
| T01 Cartilage, T03 Joint tissues | Keep per-vertex weights, rest matrices and polygon-to-material mapping. | Weighted attachment gives no evidence for a contact solver. |
| T02 Adipose | Keep both evaluated shells. Rebuilding requires the 21 shape keys including base, armature, live skin conformance, displacement and solidification in order. | One envelope covers the sampled compositions. Internal fat compartments cannot be inferred. |
| T04 Muscles and tendons | Keep the 20 gaze node inputs before preserve-volume skinning. Apply subdivision last on 374 meshes. | [Offline replay](../tools/muscles/README.md) compared all 615 viewport meshes at three walk frames. It only tests the armature step with fixed gaze. |
| T05 Heart and vessels, T06 Lymphatic | Preserve the weighted arterial, venous, cardiac and lymphatic surfaces. Eight heart meshes have render subdivision. | Vessel geometry and skin colour response cannot validate flow. |
| T07 Neural and sensory | Keep the 425 weighted objects separate from 20 helper-mounted globe objects. | Preserve helper transforms for both eyes. See the ocular inventory below. |
| T08 Viscera, T10 Fascia and coverings | Preserve original weights and shared influences, tissue slots and all render upgrades on T08. | Shared skeletal movement supplies no independent organ forces. |
| T09 Skin | Preserve the 21 shape keys including base, margin and bilateral gaze nodes, reference capture, armature, tension and final coverage geometry in order. | [Resistance](../tools/resistance/README.md) uses 145,042 intermediate vertices. Running it again on the 134,709 display vertices changes the result. |
| T11 Ocular lining estimates | Keep both posterior lid and globe references per side, plus the evaluated marginal surfaces for each composition. | The two indirect bindings need evaluated endpoints. They have no direct bone weights. |
| T12 Bulbar surface estimates | Retain both globe helpers, radial drape and translucent ordering. | The current colour approximation uses ring medians. Exact opacity needs the original per-vertex attribute. |
| 25 Hair | Keep bank order, strand order, all active guide points, radius profiles, triangle triples and barycentric weights. | Separate dormant pools support beard activation. The complete candidate pool is required to reproduce every original amount setting. |

### Tissue subgroups

These are disjoint subsets **within** each listed layer. Eye and lid meshes use membership in the [gaze samples](../tools/eyes/summary.json). Other rows group the assigned [material slot families](../crates/body-render/src/pages/tissue.rs), counting a mixed mesh once. Numbered shader variants share a table label only. “Organ” is a material category and can cover several structures. T01, T03 and T06 each have one slot family, respectively Cartilage, Cord and Lymph.

<!-- begin tissues -->

| Layer | Group | Meshes | Upgrades | View V | View T | Full V | Full T |
| --- | --- | --- | --- | --- | --- | --- | --- |
| T04 | Cord | 142 | 12 | 98,708 | 194,508 | 503,944 | 1,004,678 |
| T04 | Cord + Muscle | 444 | 344 | 921,270 | 1,842,578 | 5,292,274 | 10,584,498 |
| T04 | Eye muscles | 12 | 12 | 8,794 | 17,540 | 52,644 | 105,240 |
| T04 | Lid structures | 8 | 4 | 37,238 | 74,448 | 200,478 | 400,928 |
| T04 | Muscle | 9 | 2 | 1,507 | 2,828 | 6,787 | 13,388 |
| T05 | Artery | 63 | 0 | 102,348 | 201,334 | 102,348 | 201,334 |
| T05 | Heart | 17 | 8 | 31,661 | 62,802 | 99,077 | 197,047 |
| T05 | Vein | 47 | 0 | 70,158 | 138,072 | 70,158 | 138,072 |
| T07 | Brain | 306 | 0 | 379,676 | 752,504 | 379,676 | 752,504 |
| T07 | Cord | 2 | 0 | 5,510 | 11,004 | 5,510 | 11,004 |
| T07 | Globe parts | 20 | 0 | 16,930 | 33,068 | 16,930 | 33,068 |
| T07 | Nerve | 111 | 0 | 164,937 | 323,278 | 164,937 | 323,278 |
| T07 | Organ | 6 | 0 | 1,116 | 2,198 | 1,116 | 2,198 |
| T08 | Bile | 1 | 1 | 363 | 722 | 2,168 | 4,332 |
| T08 | Bowel | 7 | 6 | 16,730 | 33,228 | 95,836 | 191,243 |
| T08 | Cartilage | 9 | 5 | 4,956 | 9,652 | 26,287 | 52,152 |
| T08 | Liver | 3 | 2 | 4,206 | 8,293 | 17,466 | 34,813 |
| T08 | Lung | 25 | 25 | 45,309 | 88,390 | 267,397 | 530,340 |
| T08 | Organ | 55 | 36 | 71,363 | 141,349 | 418,810 | 835,759 |
| T10 | Cord | 38 | 0 | 66,741 | 127,765 | 66,741 | 127,765 |
| T10 | Organ | 18 | 0 | 13,460 | 24,573 | 13,460 | 24,573 |

<!-- end tissues -->

The [tissue sample streams](../tools/tissue_material/README.md) preserve per-slot colour samples for the selected topology. [Skin shading](../crates/skin/src/lib.rs) uses [eleven floats per evaluated vertex](../tools/skin/README.md) with frame 240 controls. Retain the private samples for exact replay of this shader. Recovering full surface appearance would also require corner normals on T02 and T09, the original texture and bump graphs, lighting and colour transforms. The render supplement records eight zero normals in T04. [Matched camera results](whole-model.md) describe an earlier renderer and cannot certify this bake.

### Eyes, lids and attachments

Each row sums **two** meshes, left and right, already counted above. “all” covers the five measured gaze samples. “vertical” covers up and down. Horizontal gaze and convergence change 36 meshes. Vertical gaze adds eight lid structures, T02 and T09 for a total of 46. The skin then carries the lash anchors. These are [archived samples](../tools/eyes/README.md). This crosswalk adds no gaze, blink or animation controls.

<!-- begin eyes -->

| Layer | Both sides | Gaze | View V | View T | Full V | Full T |
| --- | --- | --- | --- | --- | --- | --- |
| T04 | Inferior oblique muscle | all | 1,152 | 2,296 | 6,892 | 13,776 |
| T04 | Inferior rectus muscle | all | 1,740 | 3,472 | 10,420 | 20,832 |
| T04 | Inferior tarsus | vertical | 1,732 | 3,456 | 1,732 | 3,456 |
| T04 | Lateral rectus muscle | all | 1,604 | 3,200 | 9,604 | 19,200 |
| T04 | Levator palpebrae superioris | vertical | 19,374 | 38,736 | 116,214 | 232,416 |
| T04 | Medial rectus muscle | all | 1,256 | 2,504 | 7,516 | 15,024 |
| T04 | Palpebral part of orbicularis oculi | vertical | 13,280 | 26,560 | 79,680 | 159,360 |
| T04 | Superior oblique muscle | all | 1,754 | 3,500 | 10,504 | 21,000 |
| T04 | Superior rectus muscle | all | 1,288 | 2,568 | 7,708 | 15,408 |
| T04 | Superior tarsus | vertical | 2,852 | 5,696 | 2,852 | 5,696 |
| T07 | Anterior chamber of eyeball | all | 516 | 1,024 | 516 | 1,024 |
| T07 | Anterior segment of eyeball | all | 832 | 1,664 | 832 | 1,664 |
| T07 | Cornea | all | 644 | 1,280 | 644 | 1,280 |
| T07 | Iris | all | 3,468 | 6,496 | 3,468 | 6,496 |
| T07 | Lens | all | 1,602 | 3,196 | 1,602 | 3,196 |
| T07 | Posterior segment of eyeball | all | 1,604 | 3,200 | 1,604 | 3,200 |
| T07 | Retina | all | 1,548 | 3,088 | 1,548 | 3,088 |
| T07 | Sclera | all | 1,154 | 2,240 | 1,154 | 2,240 |
| T07 | Vitreous body | all | 5,550 | 10,872 | 5,550 | 10,872 |
| T07 | Zonular fibres | all | 12 | 8 | 12 | 8 |
| T11 | Marginal conjunctiva estimate | all | 6,552 | 12,096 | 6,552 | 12,096 |
| T12 | Bulbar conjunctiva estimate | all | 25,088 | 49,152 | 25,088 | 49,152 |

<!-- end eyes -->

The [ocular palette](../crates/body-render/src/pages/ocular.rs) gives separate treatment to the iris, cornea, sclera, retina, margin and bulbar surface. [The shader](../crates/body-render/src/body.wgsl) discards the clear optical media fragments and blends the two corneas and two bulbar layers. Their full topology remains in the inventory. The source assigns the sclera material to the zonular fibres. The recorded right-side fibre offset remains a known source defect. Reproducing optical transport needs refraction and the original shader attributes.

## Groom regions

The [pool register](../research/hair.csv) counts authored candidates. The active set is the evaluated saved result before cuts. Bank numbers follow the assembly manifest. Control numbers index the [regional length controls](../crates/life/src/hair.rs) for the 19 active banks. Both start at zero. The three empty banks use the [beard evaluator](../crates/assembly/src/beard.rs). The ribbon columns are derived before cuts from two vertices per control point and two triangles per segment.

<!-- begin groom -->

| Bank | Region | Control | Pool | Active | Points each | Points | Ribbon V | Ribbon T |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | Abdomen | 0 | 13,310 | 9,887 | 7 | 69,209 | 138,418 | 118,644 |
| 1 | Brow L | 1 | 600 | 408 | 9 | 3,672 | 7,344 | 6,528 |
| 2 | Brow R | 2 | 600 | 424 | 9 | 3,816 | 7,632 | 6,784 |
| 3 | Cheeks | beard | 3,067 | 0 | 7 | 0 | 0 | 0 |
| 4 | Chest | 3 | 22,025 | 16,360 | 7 | 114,520 | 229,040 | 196,320 |
| 5 | Fine facial hair | 4 | 1,246 | 930 | 7 | 6,510 | 13,020 | 11,160 |
| 6 | Foot tops | 5 | 3,732 | 2,742 | 7 | 19,194 | 38,388 | 32,904 |
| 7 | Forearms | 6 | 16,866 | 12,496 | 7 | 87,472 | 174,944 | 149,952 |
| 8 | Hand backs | 7 | 3,475 | 2,538 | 7 | 17,766 | 35,532 | 30,456 |
| 9 | Jaw and chin | beard | 2,636 | 0 | 7 | 0 | 0 | 0 |
| 10 | Lower back | 8 | 37,058 | 27,426 | 7 | 191,982 | 383,964 | 329,112 |
| 11 | Lower lashes L | 9 | 117 | 78 | 10 | 780 | 1,560 | 1,404 |
| 12 | Lower lashes R | 10 | 117 | 78 | 10 | 780 | 1,560 | 1,404 |
| 13 | Lower legs | 11 | 40,324 | 29,857 | 7 | 208,999 | 417,998 | 358,284 |
| 14 | Shoulders | 12 | 15,911 | 11,844 | 7 | 82,908 | 165,816 | 142,128 |
| 15 | Thighs | 13 | 36,547 | 27,015 | 7 | 189,105 | 378,210 | 324,180 |
| 16 | Underarms | 14 | 1,397 | 1,026 | 7 | 7,182 | 14,364 | 12,312 |
| 17 | Upper arms | 15 | 47,610 | 35,265 | 7 | 246,855 | 493,710 | 423,180 |
| 18 | Upper back | 16 | 34,708 | 25,756 | 7 | 180,292 | 360,584 | 309,072 |
| 19 | Upper lashes L | 17 | 180 | 125 | 10 | 1,250 | 2,500 | 2,250 |
| 20 | Upper lashes R | 18 | 180 | 125 | 10 | 1,250 | 2,500 | 2,250 |
| 21 | Upper lip | beard | 280 | 0 | 7 | 0 | 0 | 0 |
|  | Total |  | 281,986 | 204,380 | varies | 1,433,542 | 2,867,084 | 2,458,324 |

<!-- end groom -->

The [fibre renderer](../crates/body-render/src/pages/fibres.rs) builds camera-facing ribbons in chunks of at most 4,096 guides, with a separate upload key for each region and starting strand. The fragment shader shades the ribbons using the region pigment. A trim can remove coincident tail segments from the draw while retaining original guides for extension. GPU radius encoding and pigment variation are approximations.

The [groom replay](../tools/groom/README.md) checks all 22 pools under saved, walking, dense and zero-amount settings. Complete source-level reconstruction needs rank, maturity, triangle-local offsets, radii and candidate order for all 281,986 curves. The editable pack contains 204,380 active guides. A separate checked bank supplies 5,983 beard candidates across Cheeks, Jaw and chin, and Upper lip. Its [activation and recovery](beard-step.md) use the selected skin and original uncut guides. The remaining 71,623 inactive candidates require the original pool data. No scalp guides are present in this inventory.

## Visibility, coverage and verification

[Shorts](../crates/body-render/src/pages/shorts.rs) are generated from the evaluated skin and coverage bounds. Two closed halves, each with 65 rings of 96 vertices and two cap centres, give **12,484 vertices and 24,960 triangles**. This is runtime geometry outside the 26 bits. [Renderer::draw_scaled](../crates/body-render/src/lib.rs) draws the opaque garment first even with mask zero. The shader also suppresses the original fitting geometry and protected interior. A visible-only path must retain the fitting inputs and coverage checks for every view.

[Static page visibility](../crates/body-render/src/pages/bake.rs) uses the layer mask and conservative projected bounds. The audit checks every page bound against its packed vertex positions. The [studio loader](../crates/host/src/studio/pack.rs) fetches the selected layers at the requested detail level. Camera bounds then determine which of their pages to draw.

The [studio presets](../crates/host/src/camera.rs) group layers differently from the individual bits. Skeleton includes teeth. Bones & muscles adds T01, T03 and T04 to Skeleton. Organs covers T05–T08, including the T07 globe parts. Exterior (`skin`) selects T09, T11, T12 and Hair. The exterior also uses a small subset of the T07 eye geometry from `eyes.bin` when the full T07 layer is hidden.

For the native regression's front head view at 480 × 800, zoom 6, focus 1.600 m and zero pan, pages show **retained / enabled** after conservative bounds testing. T counts all triangles in the retained static pages, including occluded triangles. Counts exclude the live surfaces, ribbons, garment and separate eye subset. The two static pages for Exterior come from T12. The native head check and this independent calculation agree on the all-layers page counts. The other rows are calculated from the same bounds and preset masks.

<!-- begin visibility -->

| Preset | Mask | View pages | View T | Full pages | Full T |
| --- | --- | --- | --- | --- | --- |
| all | 0x3ffffff | 79 / 119 | 8,349,055 | 138 / 212 | 15,789,117 |
| skeleton | 0x18007ff | 36 / 75 | 3,913,391 | 36 / 75 | 3,913,391 |
| muscles | 0x1806fff | 56 / 95 | 6,232,135 | 106 / 177 | 12,436,541 |
| organs | 0x0078000 | 19 / 20 | 1,915,430 | 28 / 31 | 3,151,086 |
| skin | 0x2680000 | 2 / 2 | 49,152 | 2 / 2 | 49,152 |

<!-- end visibility -->

### Complete rest buffers

<!-- begin buffers -->

| Rest geometry | Viewport | Full |
| --- | --- | --- |
| Static files / pages | 28 / 119 | 40 / 212 |
| Indexed static triangles | 12,595,064 | 24,073,144 |
| Static GPU bytes | 238,283,144 | 447,918,640 |
| Editable surface GPU bytes | 19,538,628 | 19,538,628 |
| Uncut ribbon GPU bytes | 83,559,960 | 83,559,960 |
| Garment GPU bytes | 599,136 | 599,136 |
| Total vertex and index bytes | 341,980,868 | 551,616,364 |

<!-- end buffers -->

These are complete buffer sizes with local u16 ribbon indices. They exclude textures, staging allocations, CPU copies and compression. The 59,703,130-byte editable file includes source arrays and samples and is a different measurement. The 12–32% [composition series](../tools/fat/README.md) touches four mesh IDs, 57, 1000, 1001 and 1652, and the evaluated guide positions. Gaze and walk require their [separate pose supplements](../tools/render_states/README.md). This bake covers rest composition only.

### Reproduce the audit

The runtime uses Rust and its GPU shaders. The [Python audit](../scripts/layer_crosswalk.py) is an independent offline check. Public tests need Python 3.10 or later. Private checks need NumPy, the [original verified inputs](whole-model.md), the [beard bank](beard-step.md) and an uncompressed bake. Use a fresh ignored output directory and retain the private data locally.

~~~powershell
python -m unittest discover -s scripts -p test_layer_crosswalk.py
cargo run --locked --release -p human-studio-bake -- .local/runtime/model.hgp .local/audit --raw
python scripts/layer_crosswalk.py --bake .local/audit/bake
& $env:BLENDERCLI_EXE scripts/layer_crosswalk.py --bake .local/audit/bake --source "$env:STUDY_DIR/Groom.blend"
~~~

For a fresh source comparison run `python scripts/audit_studio_sources.py --blender "$env:BLENDERCLI_EXE" --study "$env:STUDY_DIR"`. This separately opens the pinned study with BlenderCLI, repeats the mapping, both mesh exports and the material evaluations in a temporary tree under `.local`, and compares all nine files byte for byte by SHA-256. The check also verifies the source scene digest before and after extraction. It requires the original study files and the trusted BlenderCLI build used to produce the private exports.

The last crosswalk invocation above also compares the original and evaluated mesh and groom counts without saving the scene. Add `--write` to refresh the checked tables after reviewing changes. The script verifies pinned source, manifest and chunk digests, reconstructs draw boundaries, checks ordered static corner positions and blend groups, and compares editable geometry, attachments, radii and samples. It also checks the 20 composition payloads and beard bank in the adjacent raw model.hgp. The default Rust baker uses [lossless compression](../crates/capture-codec/src/lib.rs) and checks decoded bytes against each input. Use `--raw` for this independent audit. Geometry checks cannot establish pixel equality or anatomical accuracy.

The separate [native GPU comparison](../crates/body-render/src/pages/bake/tests.rs) compares 480 × 800 RGBA outputs from the original and baked render paths. It checks all 26 isolated masks at rest, mixed views, a zero mask, the 32% composition and return to rest at both detail levels. The local comparison passed for these views. This leaves arbitrary cameras, animation, other hardware and Blender shader parity unverified.

~~~powershell
cargo test --locked --release -p human-body-render baked_matches_cold_layers_masks_and_composition -- --ignored --nocapture
~~~
