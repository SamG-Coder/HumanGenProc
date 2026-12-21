# Motion, rigging and portable animation

The [recorded walk in the hybrid browser](recorded-walk.md) is available for pose inspection and playback. The following proposal covers portable animation export.

**Design proposal.** The first acceptance case is a repeatable walk from a versioned reference rig through the Rust evaluator to a reloaded GLB. The test must run without a GPU. All numeric tolerances below are proposed engineering budgets. Anatomical accuracy needs a separate comparison against independent data.

## What the existing project can establish

| Local reference | Use | Limitation |
| --- | --- | --- |
| PSN511-motion checks, nodes.csv and controls.csv | Inventory 247 joint nodes, 218 mesh nodes, 21 region nodes and 165 controls. Preserve stable IDs, parentage, units, sign, defaults and notes. | A helper node can carry several bones. Node counts cannot establish anatomical completeness. |
| single-axis-sweep.json, channels-all.json, blender-compare.json, patella-L.csv and its right counterpart | Reproduce the neutral pose and per-control response, including dependent transforms. | Matching an earlier implementation can reproduce its errors. |
| gait.py, subject01_walk1_ik.mot and gait-grounded.csv | Compare retargeted motion, support phases and heel, ball and toe heights. | The driving trial belongs to a different person. The historical individual’s gait is unknown. |
| PSN511-assembly-film | Reproduce the 480-frame, 30 fps presentation as an optional timeline with separate visibility tracks for bones, vessels, organs, muscle and skin. | Its stride blending, in-place framing and 12% to 32% fat transition are presentation choices. Keep them out of calibration. |

Record each input hash, source revision, units, coordinate frame, cohort, permitted use and evidence class. Separate measured observations, fitted curves, retargeting and artistic overrides in the manifest. The public reference includes the node graph, controls and patella sweeps. Keep third-party trials local until redistribution terms are checked independently. Publish newly authored synthetic regression fixtures alongside the Rust tests.

## Delivery sequence and ownership

1. **Rig importer.** Validate unique IDs, a cycle-free parent graph, complete mesh bindings, finite rest transforms and orthonormal joint frames. The reference uses millimetres, subject left along +X, front along −Y and up along +Z. Map positions to metres with (x, z, −y) / 1000. Conjugate rotations by the same basis change and recompute inverse binds in the destination frame. Check handedness with asymmetric landmarks. A head and tail leave roll unresolved. Require a source frame or documented landmark plane before enabling that axis.
2. **Constraint evaluator.** Compile a dependency graph once per rig revision. Keep independent controls distinct from derived poses. Sample in seconds, convert degrees to radians at the boundary, evaluate coupled curves and solve contact constraints before publishing a pose. Start with knee flexion driving tibial glide, rotation and patellar travel. Then cover the ankle and foot chain, forearm, shoulder girdle, axial chain, hands and jaw. Reject unsupported combinations even when each scalar is in range. Freeze unverified axes and expose their status in the inspector.
3. **Muscle and skin evaluator.** Anchor origins and insertions in each bone’s rest frame. Evaluate via points, moving points and approved wrapping surfaces after the skeletal solve. Compare path length and signed moment arm against reference curves over the supported domain. Track wrap discontinuities and penetration. Deform visible tissue from the solved paths and validated corrective shapes. Keep activation unavailable without a calibrated model. Rebind changed proportions from landmarks and invalidate cached clips when the rest frame changes.
4. **Clip and bake worker.** Accept timed targets from the editor or WebMCP through the same Rust validator. Evaluate the entire transaction on a scratch state. Use integer sample indices with a rational rate, ordered constraints, deterministic seeds and bounded solver iterations. Save root travel separately from the in-place pose. Test stance in world space before subtracting root travel. Store clip hash, rest-pose hash, evidence revision, solver settings, events and residuals. Publish atomically after validation. Cancellation leaves the last good clip intact.
5. **Export and verification.** Write glTF 2.0 joints, inverse binds, normalized weights, local translation and quaternion channels, plus supported morph tracks. Keep quaternion signs continuous, times strictly increasing and loop endpoints explicit. Declare any unsupported deformation, visibility or effect track before export. Offer a versioned sidecar or fail if a standalone file cannot reproduce the requested result. Reload using an independent reader and compare sampled world transforms and deformed landmarks.

TreeGen’s editor/export.js provides a useful boundary for JavaScript download and animation handling. Its editor/model-export.js compaction approach requires a shared remap for every vertex attribute, joint index, weight and morph delta. Avoid inheriting its plant rig’s 64-bone default. Query backend capacity and partition draw palettes while preserving the canonical joint IDs. Keep solver logic in Rust across native and WASM. Compare the same clips before testing renderer-specific optimizations.

## WebMCP contract

Expose rig inspection, candidate binding, pose validation, preview, baking, cancellation and export separately. Return writable controls, dependent channels, units, source IDs and supported combinations. Require an expected revision on every mutation. AI suggestions use the same checks and undo history as slider edits. Tool calls cannot provide executable scripts or bypass the coverage policy.

For example, requesting 140 degrees on the imported left knee would return the following fields inside the WebMCP error object. The interval comes from the existing control table and is specific to that rig.

```json
{
  "code": "CONTROL_OUT_OF_RANGE",
  "control": "Lknee",
  "sample": 42,
  "requested": 140,
  "unit": "deg",
  "allowed": [-0.5, 132.9],
  "source": "knee",
  "committed": false
}
```

Also distinguish STALE_REVISION, UNVERIFIED_AXIS, COUPLED_LIMIT, CONTACT_UNREACHABLE, SOLVER_DIVERGED and EXPORT_LOSS. Include implicated IDs, residuals with units and the first failing time where applicable. Never silently clamp or drop a track.

## Acceptance gates

| Gate | Required evidence |
| --- | --- |
| Import | Every source row mapped or explicitly quarantined. No dangling parents, duplicate IDs, invalid bind matrices or accidental left/right swaps. |
| Regression | Replay neutral, both endpoints and intermediate samples for every supported control. Compare every rigid transform to the reference within 0.5 mm and 0.25°. Test invalid inputs just outside each bound and at coupled extremes. |
| Anatomy | Review paired landmarks, joint spacing, attachment drift and muscle paths through the entire clip. Require documented per-region uncertainty bounds before claiming anatomical validation. Flag gaps in independent data. |
| Gait | Target at most 2 mm floor penetration and 5 mm horizontal slip per planted contact interval. Split heel and toe intervals during rollover. Check loop pose and velocity with root travel removed. |
| Portability | Native and WASM agree within 0.1 mm and 0.05° on test landmarks and orientations. Require zero glTF validator errors, review warnings and compare decoded GLB samples at keys and midpoints within 1 mm and 0.5°. |
| Performance | Record hardware, browser, rig size, active tissue layers, cold and warm timings, p50/p95 frame cost, peak memory and allocations. Target p95 under 4 ms for rig and path evaluation at 60 Hz on the named reference desktop. Benchmark full deformation separately. |
| Presentation | Inspect all layers together in front, side and rear views at rest, contact and peak flexion. Apply opaque shorts before preview and exclude concealed geometry and textures from public exports. Validate the reopened asset with overlays disabled. |

## Optional cinematic effects

Use artist-authored surface markers and time-coded decal or particle presets with colour, opacity, lifetime and seed. Bind markers to deforming triangles using barycentric coordinates and reject stale topology. Test repeatable playback, scrubbing and bounds. Keep these effects separate from physiology and exclude wound prediction and vascular targeting.

## References for implementation

- [Lundgren et al., 2008](https://doi.org/10.1016/j.gaitpost.2007.10.009) measured foot-segment motion during walking in six subjects. Use gait excursions as task-specific comparisons. They cannot establish universal joint stops.
- [OpenSim Muscle Editor](https://opensimconfluence.atlassian.net/wiki/spaces/OpenSim/pages/53090145) describes attachment and wrapping representations. Each muscle still needs its own evidence.
- [Khronos glTF 2.0 specification](https://github.com/KhronosGroup/glTF/blob/main/specification/2.0/Specification.adoc) and [glTF Validator](https://github.com/KhronosGroup/glTF-Validator) define the interchange and conformance checks. Geometry comparisons cover errors a format validator cannot detect.
