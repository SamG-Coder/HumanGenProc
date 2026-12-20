# HumanGenProc delivery plan

## First product decision

Build one adult male character that can be edited, animated and reopened on two hosts. Start with **one reversible beard trim**. That small change exercises the asset importer, persistent strand identities, skin attachments, Rust validator, WebMCP, undo, GPU uploads and the TreeGen-style inspector. It also reveals a trap in the original study. All three beard regions start hidden. The acceptance fixture must explicitly enable a region with strands longer than the trim cap and prove that lengths changed.

The reference is a sequence of Blender studies. Do not silently combine a preliminary skeleton, a later rig and a separate eye audit into a fictional master scene. Freeze a mutually consistent local assembly, record differences from [the archive](research/README.md), and keep the source files untouched. A model can reproduce a known defect perfectly. Report reproduction, biological support, visual quality and performance separately.

## Architecture and ownership

Proposed paths below assign write ownership to implementation agents. Keep contracts small enough to review in separate commits. The integrator owns workspace dependencies, schema revisions and cross-module tests. Each owner provides a success fixture, a failing fixture and a migration or rollback path.

| Agent | Owned paths | Input → deliverable | Start after |
|---|---|---|---|
| A • Evidence | tools/reference, research | Revision, licence and source manifest → stable part IDs, support and uncertainty by field | Now |
| B • Core | crates/model, crates/commands | IDs and units → immutable revisions, seeded edits, history and schema | A defines IDs |
| C • Import | crates/pack, tools/blender | Read-only evaluated copy → versioned chunks, rest frames, bindings, counts and digests | A and B agree on conventions |
| D • Graphics | crates/render-api, crates/render-wgpu | Snapshot and dirty ranges → WebGPU and native presentation, bounds and memory ledger | B snapshot fixture |
| E • Hosts | apps/web, apps/native | Control metadata → entry screen, workspace, inspector, timeline and recovery | B schema |
| F • Automation | crates/agent, adapters/webmcp | Same command enum → registered tools, grants, typed errors, native stdio adapter | B schema |
| G • Hair | crates/groom | Skin anchors and region masks → strand generation, trims, dye, regrowth and detail levels | C test patch |
| H • Motion | crates/rig, crates/animation | Nodes and sourced constraints → bind, solve, retarget, bake | B and C |
| I • Anatomy | crates/tissues, crates/face | Landmarks and rig → muscle paths, organ attachments, skin folds, eyes and jaw | C and H rest frames |
| J • Life history | crates/body, crates/history | Calibrated segments and dated inputs → composition, age and exposure state | B, then I for deformation |
| K • Output | crates/export, adapters/download | Frozen evaluation → GLB, sidecars and independent reimport | C and H sample clip |
| L • Effects | crates/effects | Timed surface events → replayable visual tracks | I topology and K track format |
| M • Verification | tests/parity, tests/coverage, benches | Independent fixtures → loss reports, privacy tests and hardware traces | Start with A, review every milestone |

### Shared data contract

- Rust owns all character generation and validation. Persist schema version, source pack digest, algorithm versions, seed, revision, parameters, protected locks, treatment history and rational clip time. Separate camera state and derived caches. Use independent random streams for each feature and stable entity ID so changing an iris never rerolls hair.
- Import source millimetres as metres using (x, z, −y) / 1000. Store rotations as validated unit quaternions, solve angles in radians and expose labelled degrees. Use anatomical left and right. Track a mapping from each original slot to every resulting surface range. Quarantine unresolved axes and fragments.
- Dispatch typed intent → check session and revision → validate against evidence → evaluate a disposable candidate → compare affected layers → approve → commit once. A stale reply cannot replace a later revision. Undo restores the earlier values with a fresh monotonic revision. Exports pin an immutable snapshot.
- Evaluate in dependency order. Stature sets the rest skeleton. Composition updates tissue volumes, skin bindings and collision bounds. Motion solves constrained joints and muscle paths. Facial motion and skin determine attachment frames. Hair and effects follow those frames. A dye change skips the skeleton. A height change invalidates dependent bakes.
- Use a renderer-independent Rust interface with a headless audit consumer. Share WGSL and wgpu between the WASM browser host and Windows first. Keep file dialogs, WebMCP registration and browser downloads at the edge. Reuse patterns from [TreeGen at the reviewed revision](https://github.com/SamG-Coder/ProcThreeTree/tree/5df8658d11978d37c63622b7d07b191880ef7ec1) after checking human animation and attribute support.

## Milestones and stop conditions

### M0 • Freeze the reference

A and M inventory every enabled layer. Run the public checks and add a synthetic asymmetric joint, triangle and strand with known transforms. C compares the local evaluated assembly against its own manifest. Record missing facial surfaces, ocular contacts, muscle penetrations, ear fold loss and unsupported attachments as named regression cases. Resolve redistribution rights before shipping asset packs. Keep project-authored synthetic fixtures available for clean-clone CI.

**Exit** requires a signed-off mapping report, explicit exclusions, reproducible fixture builds and local full-layer depth views. The current archive supports investigation. It cannot satisfy this gate by itself.

### M1 • Execute the same haircut twice

B, D, E and F work in parallel from one versioned test vector. G delivers the first real anchored strand patch. Start with a locked page. Visitors must personally confirm they are older than 18 before any project, thumbnail, renderer or tools load. Avatar ages independently span 18–65. Enforce opaque blue coverage before presentation, including comparison, debug, preview and export. Fail closed if coverage fails.

1. Open the same seeded fixture on native and web. Select the chin, inspect units, trim to 3 mm and undo.
2. Repeat with inspect → groom edit → preview apply through the [WebMCP adapter](docs/webmcp.md). Compare affected IDs and restored state. Test a stale preview, an invalid region, a disconnected browser and an unsupported browser.
3. Show shortened fibres at the same camera and exposure. Measure GPU writes. Require zero unrelated geometry uploads. Verify that a camera orbit does not regenerate the groom.

**Exit** requires identical state changes across input methods, a visible trim, no pre-entry data fetch and zero uncovered frames. An invisible no-op fails.

### M2 • Match the assembled body and walk

H and I reproduce rest landmarks, joint axes, muscle paths, face, skin and organ attachments. K bakes a walk and reloads the covered GLB in an independent reader. Test a rejected knee command and invalid interpolation between valid keys. Unknown constraints must be visible to agents. Include jaw opening, blink, lateral gaze and close-up lid, ear and mouth junctions. Compare all loaded layers with depth and signed distances. Keep a separate full-resolution audit mode.

**Exit** uses the [motion tolerances](docs/motion.md) and [render tests](docs/rendering.md). Require no unexplained missing part, new penetration, unreported track loss or recoverable concealed geometry. Target p95 frame interval ≤16.7 ms at 1080p high interactive quality. Report full-fidelity timings separately. A skipped GPU run stays unverified.

### M3 • Vary the character without losing registration

J and I rebuild stature from segment proportions, then replay the 21 fixed-lean fat settings and four 211-frame walk checks. Keep the historical 12–32% sweep distinct from a longitudinal diet. Implement energy and macro intervals, activity, age, exposure, freckles, tan, skin response and seeded linked or independent irises. G extends body, lash, brow and facial controls to scalp, regional hair-off, regrowth, combing, fades and dye history. F exposes each validated operation through the same schema.

**Exit** requires round-trip edits, stable locks, source status for every curve, attachment checks at extremes and explicit warnings for unsupported years or regions. No extrapolated body or hair curve may be presented as an individual measurement.

### M4 • Ship repeatable creative exports

L adds optional region-bound blood colour, flow, particle spray and stain tracks for fictional animation. Use seeded visual presets and measured rendering behaviour such as gravity, scale and surface motion. Keep physiological claims out of uncalibrated effects. K bakes the tracks separately with declared format losses. M tests playback, scrub, cancellation, reimport and device recovery on both hosts.

**Exit** requires a repeatable protected export, performance traces, a rights review, first-load and recovery tests, and a clean install by an independent reviewer. Publish supported capabilities and unresolved limits per platform.

## Commit discipline

Use small commits in dependency order. Start with the failing case in a branch, then include its fix and passing test in the change submitted for review. Keep generated data changes separate from solver changes. Record the fixture digest, commands, residuals and visual evidence with each change. Reject optimisations that improve timing by omitting enabled tissue, lowering resolution or changing seed. See [contribution checks](CONTRIBUTING.md).
