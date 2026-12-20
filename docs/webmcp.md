# WebMCP and native agent control

Design proposal. The examples below are contract tests to implement. All IDs, timings and limits in the examples are synthetic fixtures. No example assigns a physiological constant.

## One command path from the first editor build

Rust owns the command enum, argument types, validation, permission checks, transactions and results. Generate versioned JSON Schemas and TypeScript bindings from the Rust types. Pin the generated schemas in CI and review changes alongside saved-project migrations. Sliders, undo, browser agents and the optional native bridge all dispatch through that same core. Map each stable ID to an explicit wire name and reject duplicate mappings at build time.

* **Browser.** Chrome documents an [origin trial and local testing flag](https://developer.chrome.com/docs/ai/webmcp) and [changes across releases](https://developer.chrome.com/docs/ai/webmcp/updates). Use the imperative API in a secure top-level document with Permissions-Policy set to tools=(self). Feature-detect document.modelContext and registerTool, await registration and bind registrations to the unlocked session's AbortSignal. Keep a failed registration from leaving half a toolset active. Show availability in the editor. With an unsupported browser, retain the complete manual editor and offer no agent tools. Recheck the API against the target Chrome build for every release.
* **Native.** An opt-in local [MCP server](https://modelcontextprotocol.io/specification/2025-11-25/server/tools) uses stdio, negotiated protocol versions, tools/list and tools/call. Pair with a single unlocked editor session through a user-approved local channel. No listening network socket, shell commands or unrestricted filesystem calls. WebMCP registration alone provides no desktop MCP server.
* **Results.** Return a JSON object from browser execute, including recoverable failures as [structured results](https://developer.chrome.com/docs/modern-web-guidance/guides/webmcp/agentic-javascript-tools). On native MCP, wrap the same object in structuredContent and mirror its serialized JSON in a text content block. Set isError for tool failures. Reserve protocol errors for invalid RPC envelopes, unknown methods and similar protocol failures. Advertise an output schema covering success and failure.

## Session boundaries

1. Before the visitor personally confirms being older than 18, load only the gate. Keep project state, thumbnails, tool registration and native pairing locked. Character age is a separate integer from 18 through 65. An agent cannot supply the visitor's answer.
2. Require a functioning opaque blue modesty cover before exposing the model. Apply it in every camera, debug pass, thumbnail and frame of a bake. Require equivalent geometry coverage for exports that could discard an overlay. Block output if coverage cannot be guaranteed. Provide no command for removing the cover or returning raw buffers.
3. Grant read, preview, apply and bake separately for this session and project. A preview is disposable. Applying it needs a visible user decision tied to its exact diff. A bake needs approval of the clip, cost estimate and output type. Publishing or saving outside the project is a separate user action. Treat imported labels as untrusted text.
4. Check the grant and session generation at entry, before committing a change and before returning a result. On lock, navigation or project switch, revoke grants, abort registrations, invalidate previews and handles, stop workers and discard incomplete output. Reject stale callbacks even during registration races. Never return local paths, access tokens, raw research records or stack traces.

## Version 1 contracts

Each input is a closed JSON object with required integer v equal to 1. Require an opaque project handle on every call. Mutations also require revision (nonnegative safe integer) and requestId (opaque string). Resolve handles only within the current session and project. Deduplicate retries by requestId and validated payload before checking revision, after checking access. Reject changed payloads reusing an ID. Keep results until session end or an advertised expiry. An expired retry must get a fresh preview.

| Core ID | Wire name | Additional input and outcome |
| --- | --- | --- |
| human.inspect | human_inspect | Read only. Return revision, available region IDs, supported operations, parameter bounds and units, rig and clip handles, constraint source IDs and capability flags. |
| human.groom.edit | human_groom_edit | Ordered array of 1–64 region operations. Return one preview and a diff. Reject the whole batch on any failure. |
| human.rig.bind | human_rig_bind | Select an approved rest pose, landmark set and rig template by handle. Return candidate binding preview, attachment residuals, verified axes and blocked controls. Apply only after [motion checks](motion.md) pass. |
| human.rig.pose | human_rig_pose | Rig, clip, integer timeMs and joint targets in declared local anatomical axes. Validate the proposed key and adjacent interpolated spans. Return preview or constraint details. |
| human.preview.apply | human_preview_apply | Consume a preview once at its base revision after approval. Return new revision and an undo handle. |
| human.animation.bake | human_animation_bake | Pin rig, clip, revision and constraint set. Accept positive rational fps (integer shorthand for denominator 1), startFrame inclusive, endFrame exclusive and supported output enum. Return a job handle. |
| human.job.status | human_job_status | Read by job handle. Return queued, running, complete, cancelled or failed with progress and a protected artifact handle only on success. |
| human.job.cancel | human_job_cancel | Cancel a job owned by this session. Preserve an already completed artifact. |

Reject unknown fields recursively, nonfinite numbers, unknown enum variants, duplicate joint targets and out-of-budget jobs before allocation. Bound string lengths, request bytes, queued jobs and total sample count. Return active budgets through inspect. Never implicitly convert units, silently clamp targets or guess a constraint for an unsupported joint.

## Example session

The barber shortens the beard, dyes the distal hair and disables chest hair. Trim limits existing strand length in mm. Dye uses sRGB hex and a normalized distance from root to tip. Disable preserves the groom for later regrowth. Keep natural pigmentation, age growth, cut length and applied dye separate. Derive stable follicle IDs from the project seed and region so adjacent regions stay unchanged.

```json
{
  "v": 1, "project": "p7", "revision": 12, "requestId": "g1",
  "operations": [
    {"op": "trim", "region": "beard.chin", "maxLengthMm": 8},
    {"op": "dye", "region": "beard.chin", "fromRoot": 0.25, "srgb": "#54392B"},
    {"op": "enable", "region": "body.chest", "enabled": false}
  ]
}
```

```json
{"ok":true,"revision":12,"preview":"pv1","changed":["beard.chin","body.chest"],"warnings":[]}
```

Apply the reviewed result with human_preview_apply. The tool cannot forge the approval through an input field.

```json
{"v":1,"project":"p7","revision":12,"requestId":"g2","preview":"pv1"}
```

```json
{"ok":true,"revision":13,"undo":"u1"}
```

Next, human_rig_pose requests a key outside a synthetic test rig's envelope. Positive flexion is defined by the rig's local axis metadata. The error tells the agent which sample failed and how to recover.

```json
{
  "v":1,"project":"p7","revision":13,"requestId":"r1",
  "rig":"rig2","clip":"walk1","timeMs":400,
  "targets":[{"joint":"knee.left","axis":"flexion","degrees":170}]
}
```

```json
{
  "ok":false,"revision":13,
  "error":{
    "code":"CONTROL_OUT_OF_RANGE","field":"/targets/0/degrees",
    "joint":"knee.left","axis":"flexion","timeMs":400,
    "requested":170,"allowed":[0,120],"unit":"deg",
    "control":"Lknee","sample":12,"source":"fixture.synthetic.knee","committed":false,
    "message":"Choose a target inside the reported interval and preview again."
  }
}
```

A valid retry with a new requestId produces a preview. After approval and application, revision 14 includes the changed clip. Bake two seconds with human_animation_bake.

```json
{
  "v":1,"project":"p7","revision":14,"requestId":"b1",
  "rig":"rig2","clip":"walk1","fps":30,
  "startFrame":0,"endFrame":60,"output":"joint_tracks"
}
```

```json
{"ok":true,"revision":14,"job":"j3","state":"queued","samples":60}
```

```json
{"v":1,"project":"p7","job":"j3"}
```

```json
{"ok":true,"revision":14,"state":"complete","samplesWritten":60,"artifact":"a9"}
```

Evaluate the same bone hierarchy, coupled constraints, supported muscle excursions and contact checks used by playback. Report missing evidence as CONSTRAINT_UNAVAILABLE. Distinguish interpolation overshoot, infeasible muscle excursion and contact failure. Include the offending time, field, quantity, units and evidence reference when available. Do not describe sampled checks as proof of continuous feasibility. Fail a bake atomically if a required check fails. Record rig, evidence pack, solver version and seed with the artifact for replay.

## Acceptance checks

* First slice ships inspect, one trim, preview and apply together. Replay identical fixtures through UI commands, WASM and native Rust. Compare canonical state, affected follicle IDs, undo restoration and structured failures. Advertise only implemented operations.
* Exercise discovery and invocation in a supporting browser with DevTools. Test unsupported browsers, denied policy, partial registration, back/forward cache restoration and lock during execution. Assert zero tools and zero model fetches before consent.
* Fuzz closed schemas, stale revisions, mismatched retries, path-like handles, foreign jobs and cancellation races. Assert no partial edits, leaked identifiers or orphan output. Exercise the native stdio handshake separately.
* Test a valid key with invalid interpolation, missing muscle data and the synthetic knee failure. Compare all 60 samples of the successful bake against playback within published solver tolerances. Verify the exclusive last frame and cancellation before artifact publication.
* Remove the cover resource in a test build and assert preview, capture and export all fail closed. Inspect reimported exports across camera angles. Keep real project data out of CI fixtures unless cleared for redistribution.
