# HumanGenProc editor

Design proposal for the adult male editor. The first useful workflow is to open a preset, change a beard with the inspector or WebMCP, compare the same pose and lighting, undo the edit and export a covered animated GLB. Each step should work without an AI assistant.

## Entry and privacy

Open the browser studio directly on the selected character. Use the URL to restore a seed or preset on the first visit, including when browser storage is unavailable. Show progress during startup and a clear message if loading fails.

Use fitted opaque boxer briefs by default on every adult model. Bind them to body deformation, exclude underlying sensitive surfaces from public render and export geometry and block presentation if coverage is missing. Keep coverage independent of user layers, isolation, wireframe, reflections, comparison views, camera clipping, debug passes and undo. Reject unsafe exports, including separable coverage over intact underlying geometry. Never put uncovered frames into preview caches. Neither a project file nor an agent can change these rules.

## Familiar layout

The references below use paths in [TreeGen](https://github.com/SamG-Coder/ProcThreeTree). They describe interaction patterns to port. Keep simulation, validation and project state in Rust. Web and native shells consume the same control descriptions and renderer interface.

| TreeGen reference | HumanGenProc behaviour |
| --- | --- |
| `editor/index.html`, `editor/workspace.js`, `editor/workspace.css` | Keep Undo, Redo, Workspace, theme, project actions and Export in the header. Switch between Character and Motion. Dock the library left and inspector right. Support resize, swap, hide and reset. At 880 CSS px or below, use one drawer at a time. |
| `editor/library.js`, `editor/library-filters.js`, `editor/virtual-list.js` | Search virtualised thumbnails by preset, body region, groom, pose and clip. Show source status before applying. Preserve the current selection across filters. |
| `editor/controls.js`, `editor/inspector.js`, `editor/detail.js` | Selecting a surface, strand group or joint opens its named inspector. Include a breadcrumb, unit, slider, exact entry, reset and source note for each numeric parameter. Distinguish measured, derived and artistic values. |
| `editor/framing.js`, `editor/compare.js`, `editor/rig-panel.js`, `editor/rig-view.js` | Frame selection, lock paired cameras, show rig and joint limits over the posed model. Compare revisions under identical lights, seed, frame and detail level. |
| `editor/growth.js`, `editor/projects.js`, `editor/recovery.js` | Separate life history in years and days from motion in frames. Save both cursors, the seed, data versions and command history. Offer recovery after entry. |
| `editor/frame-loop.js`, `editor/worker.js` | Request a frame on changes or playback. Coalesce pointer events, invalidate affected regions and discard stale worker replies by revision. Show pending detail while refining. |

## Inspector contracts

- **Body.** Start with adults aged 18–65. Solve stature through segment lengths and joint centres. Display resulting proportions, mass and regional fat. Show the nearest supported range on infeasible edits. Include separate bones, muscles, organs, fat and skin visibility, a loaded-layer checklist and depth/intersection diagnostics. Flag missing layers in every comparison.
- **Life history.** Add dated intervals with daily energy, fat, carbohydrate, protein, activity and duration. Show energy disagreements before committing. Graph predicted composition and regional changes with uncertainty. Keep manual composition overrides visible and reversible. Stop extrapolation at 65. Expose sun duration, intensity and protection, with separate previews for tan, freckles, texture and cumulative damage. Label hypothetical scenarios as simulations.
- **Face.** Permit linked or independent iris colours, a seeded randomise action and locks for features to preserve. Add gaze targets, blink, lid follow and jaw opening with valid ranges and a close-up camera. Show collision warnings against the loaded face.
- **Groom.** Select scalp, beard, moustache, fine facial hair, brows, upper or lower lashes and individual body regions. Show a capability warning for missing region data. Support side linking, no body hair, all hair off and restore. Retain saved styles while hidden. Separate age-driven growth and elapsed time since trim from density, length, curl, direction, taper and clumping. Offer comb, trim, fade, part and dye with mirrored masks, falloff, natural colour, dye colour and root regrowth. Zoom to strands for inspection.
- **Motion.** Select joint, chain or muscle overlay. Show local angles, limit arcs and evidence. Offer rig validation, target handles, keyframes, clip range, sampling rate, looping and bake. Highlight the first invalid frame with joint, axis, requested value, permitted interval and suggested correction. Preserve the last valid pose.
- **Effects.** Keep injury effects opt-in. Attach a timed event to a surface region in rest coordinates. Preview region-dependent simulated blood flow, spray and stains with a reproducible seed. Identify unsupported data and artistic overrides. Bake to a separate track and expose its size and format compatibility before export.

## One edit path

A slider drag, brush stroke and WebMCP request each use a revisioned Rust transaction. Preview a proposed change without rewriting the saved project. Recheck the base revision and limits on commit. One undo restores the prior state, including seeds and masks. Disable export of stale preview geometry. Keep Workspace → WebMCP tools discoverable, following `src/webmcp.js` and its `createToolRegistry` pattern. Show availability, input units, recent operations and structured failures. Manual editing remains available if browser integration is absent.

For example, an assistant asked to fade the cheeks from 6 mm to 2 mm should resolve the named region, preserve chin and moustache locks, preview the changed area and report any unsupported lengths. A conflicting manual edit invalidates the pending preview. The inspector and tool result should identify the same conflict.

## Export boundary

Follow the focus handling of `editor/export-menu.js`. Assess `editor/model-export.js` for tangent, index and skin conversion and `editor/export.js` for the animated `glb` and download path. Adapt a frozen, covered Rust snapshot at the web boundary. Verify bind matrices, units, coordinate conversion, material channels, hair representations and animation tracks before adopting any converter. Preserve upstream notices for reused code. Treat `editor/engine-pack.js` as packaging guidance. List losses before conversion, especially strands and particle tracks. Require explicit acknowledgement of lossy alternatives. Keep unsupported formats disabled.

## Delivery and acceptance

1. **Shell and access.** Test fresh loads, deep links, declined access, reload, recovery and pre-entry WebMCP discovery. Check 390, 880 and 1440 px layouts, keyboard-only navigation and 200% zoom. Tab traverses controls, arrows adjust sliders, Escape cancels previews and returns focus, H focuses the viewport, Ctrl/Cmd+Z undoes and Shift+Ctrl/Cmd+Z redoes. Suppress viewport shortcuts while typing.
2. **Character and grooming.** Replay equivalent manual and agent edits and compare snapshot hashes. Exercise ages 18 and 65, hidden hair restoration, independent eyes, stale revisions, unsupported values and single-step undo. Measure input-to-preview and full refinement latency separately on native and web.
3. **Motion and output.** Test limit failures at an intermediate frame, cancelled bakes and reopened GLBs. Compare sampled joint transforms and material assignments against the source snapshot. Check coverage at body extremes, every detail level, fast transitions, transparent layers and device recovery. Inspect exported geometry with removable objects hidden. Block release on any uncovered frame or recoverable sensitive surface.
4. **Life history and effects.** Verify timeline edits invalidate only dependent caches. Repeat seeded bakes after save and recovery. Confirm that removing an effects track restores the same motion and that missing evidence appears consistently in the UI and tool response.

## Head comparison

Open Design, Face and skin, Head comparison. Select a local PNG, JPEG or WebP portrait. The editor switches to the face. Choose Front or Side to match the photograph, then align the eyes and chin using scale, position and rotation. The image stays in browser memory until cleared, replaced or the page closes. It does not appear in exports.

Overlay blends the reference over the model. Colour difference reports mean absolute RGB channel error relative to 255. Dark areas match more closely and yellow to white highlights larger differences. Shape difference compares image edges at 440 by 480 pixels with one pixel of tolerance. Cyan marks reference edges, orange marks model edges and grey marks common edges. The percentage counts unmatched edge samples across both images. Both scores ignore fully transparent reference pixels. Opacity affects the display only.

Use the maps as visual guides. Camera angle, expression, grooming, lighting and background affect both comparisons. Model only hides the reference without discarding alignment. Only the two difference modes read pixels from the rendered viewport.

## Studio portraits

The left library selects a whole character. To include its optional local portrait strip, run
`python scripts/character_previews.py 01.png 02.png 03.png 04.png 05.png 06.png 07.png 08.png 09.png 10.png`
with the ten front-facing Studio head exports in preset order before building the hybrid bundle.
Keep the resulting `.local/portraits.webp` private. Without it, the character cards still work by name.

Design > Hairstyles, beards and brows renders the current character on demand.
The detached portrait surface reuses the active skin vertices, a head-only triangle selection,
eyes and facial fibres. A new edit or zoom invalidates its cached face colour and depth.
Hairstyle cards sample every other scalp root and combine the opacity of two strands.
Buzz cuts retain every root. The main view and exports always use the full cut.
Opening the grid leaves the live viewport, camera and exported settings intact.
