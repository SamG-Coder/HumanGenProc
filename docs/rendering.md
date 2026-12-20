# Rendering architecture and performance plan

**Decision pending implementation.** One Rust character evaluator serves browser and native hosts. Both start with the same portable WGSL passes through [wgpu](https://docs.rs/wgpu/latest/wgpu/). The browser target is WebAssembly with WebGPU. The native target starts with Windows D3D12, then Vulkan and Metal subject to real-device tests. Keep platform extensions behind capability checks. Exports consume evaluated geometry and animation from the core. A frame buffer cannot recover attachment points, simulation state or missing surfaces.

## What 1:1 means

1. **Data.** Every source object, tissue assignment, material slot, joint, constraint, morph and groom region needs a stable ID and an explicit conversion status. A derived surface remains labelled as an estimate. The Blender comparison model already has unresolved contacts. Matching it cannot prove anatomical validity.
2. **Shape and motion.** Keep source millimetres and axes in the import record. Apply one documented transform at the boundary into the project's canonical space. Verify handedness, winding, rest transforms, joint pivots, inverse binds and physical units by round trip. Compare each revision to the same pose, age, stature, body composition, seed and groom settings.
3. **Appearance.** Match camera, exposure, colour transforms, light placement and material inputs. Approve side-by-side views and difference images. Real-time translucency and strand shading require explicit review against Cycles. Do not promise pixel identity across different integrators.
4. **Transport.** Canonical simulation steps and command order are identical for native and Wasm. Hash integer IDs, ordered inputs and quantised reference samples. Compare floating-point positions and images within tolerances. Do not depend on GPU workgroup order or shader random-number sequences to generate the source character.

### Current comparison workload

These are offline inventories of the existing study, **not runtime performance measurements**.

| Inventory | Observed values |
|---|---|
| Evaluated scene, eye view | 2,164 mesh objects, 6,730,790 vertices, 11,302,331 polygons, zero inventory flags |
| Skin subset | 134,709 vertices, 268,755 polygons |
| Groom | 22 regions, 281,986 candidate curves, 204,380 active curves at saved defaults |
| Strand control points | 1,978,084 candidate, 1,433,542 active |

The totals sum per-object evaluated data. Mesh counts exclude hair. Record the triangle count after triangulation and keep a face-to-source lookup. At an illustrative 32 bytes per vertex and 12 bytes per triangle, the geometry alone requires **about 335 MiB or more** if every polygon produces at least one triangle. Active control points at 16 bytes each add about 22 MiB before root bindings, bone palettes, deltas, materials, textures, intermediate passes and staging. Use the actual packed buffer ledger to decide residency.

Source fingerprints for independent local comparisons, SHA-256

- `hair-eyes.json` — `27c8c93f52b4c44ec5c562071e1f314d830ec58d80b1fdbb727445d972f360bc`. Sum the vertex and polygon fields in `rows`.
- `strand-data/regions.json` — `ba77a8ac9dd6dd3168a3732755ee56527ee572ce44dce206a0eb561a063fa7be`. Sum `count` and `active` separately. Multiply each by its region's `points` before summing point counts. Pin the input revision because regeneration can change totals.

## Renderer boundary

| Owner | Contract |
|---|---|
| Rust core | Immutable scene revision, fixed-step pose, attachment topology, material parameters, deterministic seeds and dirty IDs. No window, DOM, JS, GPU handles or shader dependencies. |
| Render interface | Plain Rust types for capability requests, asset descriptors, buffer ranges, scene deltas, view parameters, quality policy and diagnostics. Accept an initial snapshot, then ordered deltas with base revision. Reject stale deltas or request a new snapshot. |
| wgpu backend | Own device creation, surface format, GPU resources, staging, cache eviction, render passes and timing. The native and web hosts supply a window or canvas and input scheduling. |
| Headless validator | Consume the same snapshot and deltas. Verify references, layout, bounds, visibility policy and resource lifecycle without a GPU. A separate offscreen GPU test exercises the shaders. |
| Host and automation | Feed the same validated commands into the core. Acknowledge revision acceptance separately from presentation. Expose displayed revision, active quality, incomplete assets, invalid bindings and timing to the editor and WebMCP. |

A height change invalidates bind transforms, muscle paths, fat and skin deformation, bounds and dependent hair frames. Dye changes only a palette range. A haircut updates the selected strand ranges and bounds. A camera move updates visibility and projected detail. Track those cases with upload counters in tests. Batch drag updates to one evaluation per presentation interval while preserving the final command. Never encode the entire model as JSON per frame.

## Loading and frame execution

- Package versioned chunks by dependency and anatomical region. Keep checksums, byte lengths, unit metadata, licence IDs and source correspondence in the manifest. Separate rest topology from optional morphs, texture mip levels and animation tracks. Give references to validated local assets when redistribution is restricted.
- After the age gate, negotiate adapter limits. Start with a covered, low-detail preview. Load the rig, deformed surface, visible groom and relevant internal layers in dependency order. Label a partial preview. Stage a replacement revision separately and publish it only after dependencies pass. Cancel stale requests and retire old buffers after submitted work completes.
- Split storage by mesh clusters with stable IDs. Start at 16 MiB pages, limit concurrent staging to two pages and check binding sizes, alignments and total allocation sizes against the granted [wgpu limits](https://docs.rs/wgpu/latest/wgpu/struct.Limits.html). The default storage binding limit is 128 MiB. A binding limit says nothing about total available memory. Reject impossible allocations before decoding large payloads.
- Evaluate constraints, bone transforms, tissue outputs and pose correctives before skinning. Reuse one deformed vertex stream across depth, shadows, shading and strand attachment. Pose before culling or use conservative animated bounds. Keep hidden tissue simulation dependencies current.
- Resolve strand roots from canonical triangle IDs and barycentric coordinates. Rebuild tangent frames on the deformed surface. Maintain a binding mesh independent of display simplification. Validate zero-area triangles and report the strand and surface IDs. Preserve stable seed-ranked subsets for density changes. Expand near strands into tapered camera-facing ribbons on GPU. Test root-to-tip dye, anisotropic highlights, fine hair coverage and motion continuity at grazing angles. Keep eyelashes and brows at full density in portrait mode. Evaluate distant coverage approximations against a dense baseline and use hysteresis to prevent popping.
- Shade skin in linear light with rest-space pores and separate pigment, vascular response, tanning and sun damage inputs. Avoid baking lighting into pigment textures. Treat corneal and tear-film transparency as separate passes. Inspect ordering with depth and object-ID captures around the eyelid.
- The opaque blue privacy cover must be ready before any character frame. Validate its coverage in motion, reflections, thumbnails and captures. Keep raw diagnostic passes inaccessible through public previews and automation. On missing coverage, fail closed. Age confirmation never authorises a bypass.
- Treat [device loss](https://developer.mozilla.org/en-US/docs/Web/API/GPUDevice/lost) as recoverable. Suspend presentation, recreate device resources from the latest committed revision and verify coverage before resuming. Return a typed unavailable state if recovery fails. The editor can still inspect parameters. Never silently substitute a renderer or reduce quality in a benchmark.

## Acceptance gates

All budgets below are **proposals** for one character at 1920 × 1080, resolution scale 1, high interactive quality. Select and record the actual reference devices before accepting or changing a target.

| Test | Proposed threshold |
|---|---|
| Browser and native playback | p95 frame interval ≤ 16.7 ms, p99 ≤ 33.3 ms on a reference desktop. Measure each host separately. |
| CPU / GPU | p95 CPU evaluation plus submission ≤ 5 ms and GPU ≤ 14 ms where timestamp queries are available. Overlap is allowed. Report unavailable GPU timing explicitly. |
| Slider to visible change | p95 ≤ 50 ms for resident material and groom edits. Report reconstruction and uncached edits separately. |
| Interactive memory | ≤ 768 MiB tracked GPU resources, ≤ 512 MiB live CPU asset heap, ≤ 32 MiB reusable staging within those budgets. Include transient peaks and retained old revisions. |
| Streaming | First covered proxy ≤ 8 MiB compressed. At 50 Mbit/s and 50 ms RTT, target ≤ 3 s from acceptance to displayed proxy. Record cold and warm loads separately. |
| Reference geometry | Exact object and active strand counts for the pinned snapshot. Proposed p99 surface error ≤ 0.25 mm, maximum ≤ 1 mm, eyelid seam and root drift ≤ 0.05 mm. Report maxima by part. |

**Reference verification** requires every expected anatomy layer loaded, enabled, evaluated and accounted for, even behind the skin. Keep physically occluded parts in the visibility audit. Use per-part occupancy, contact and depth queries alongside the covered full assembly. No missing parts, masked failures or silent proxy substitution. If memory is insufficient, report required bytes and mark the run incomplete. Interactive quality may cull or stream with explicit reporting. Benchmark both policies separately.

1. **Import gate.** A synthetic joint, skin triangle and attached strand must survive pack, load, deformation and export on both hosts. Check missing chunks, corrupt lengths, mirrored axes and zero-area bindings.
2. **Parity gate.** Compare full base anatomy and groom with the pinned snapshot. Exercise neutral, both lateral gazes, up, down, convergence, walking and changed fat. Track pre-existing defects separately. Fail on new penetrations outside documented intended contacts, unexpected exposure or dropped strand IDs.
3. **Performance gate.** Run three repeats of 120 warm-up and 1,200 measured frames each for full walk, portrait orbit, density sweep and continuous body edits. Report adapter, driver, OS, browser, build, shader revision, scene hash, visible and resident counts, CPU/GPU timers, frame tails, allocation peaks and upload bytes. Run a ten-minute edit loop to check leaks. Verify timing with wall-clock presentation intervals as well as GPU queries.
4. **Recovery gate.** Replay resize, device loss, cancellation, low-limit adapter, interrupted asset fetch and browser suspend/resume. Verify no stale revision or uncovered frame. Keep fixtures synthetic in public CI. Full local evidence needs its own run log and data permission.
