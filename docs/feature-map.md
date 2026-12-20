# Blender feature map

The [42-row register](../research/features.csv) identifies the source files behind the whole model. Paths in its source column start at the original study output folder. Scope describes **where the evidence comes from**. It does not count completed Rust features.

| Scope | Interpretation |
|---|---|
| snapshot | Count or binding verified at the frozen rest pose |
| construction | Operation in a build script. Confirm its continued effect after later modifiers |
| sample | Difference measured between specific evaluated settings |
| study | Earlier geometry, motion, diagnostic or external reference |
| branch | Separate artistic or presentation output |

## Choose the right comparison

The reference is Groom.blend at frame 240, REST, 12% body fat. In the registration scripts, full.py starts from Open-rims.blend and links the organs scene except T09 to the retained skin rig. Follow FullSource → Contact → Coupled → Measured → Lining → SkinGuide → Corners → Groom. For example, integrate.py writes Contact.blend. Selecting a similarly named intermediate file can give different geometry.

The [freeze](../tools/reference/README.md) pins both geometry and settings. The [assembly pack](../tools/assembly/README.md) carries triangulated evaluated surfaces, polygon and material assignments and active guides. It does not store the original driver expressions or a running modifier stack. The [depth comparison](../apps/compare/README.md) checks 54 front and side summaries, including the complete model. Equal summary values cannot prove equal surfaces everywhere.

## Trace a change through the model

| Input | Follow these dependencies | Check before claiming parity |
|---|---|---|
| Joint target or clip | Driver equations → pose transforms → rigid bones, weighted tissues and helper parents | Compare bone matrices and deforming vertices at the same frame. Test the jaw and hyoid together, then inspect the lips separately. |
| Body fat percent | Skin morphs → conforming adipose surface → marginal eye lining and skin-bound hair | Recheck root positions, skin folds, lid clearance and intersections. A total volume match cannot verify regional deposits. |
| Skin resistance | Reference edge lengths → posed surface → iterative corrections | Retain polygon corner order. Triangulating before the solver introduces edges that the source never used. |
| Perfusion and pulse | Regional vascular response, lag and frame timing → skin colour | Match frame rate, lighting and colour transforms. Do not interpret shader variation as vessel flow. |
| Gaze and convergence | Separate globe rotations → eye-muscle and lid weights → lining and adjacent attachments | Check both eyes together. Examine seams, tendon exposure and contact depths. Gaze follow alone does not demonstrate a blink. |
| Regional hair controls | Candidate ranks → surviving guides → evaluated skin triangles → tangent frames, radius and pigment | Check all 22 regions including zero-count groups. Rest geometry alone cannot regenerate disabled candidates. |

### Bones, muscles and organs

The [slot map](../tools/mapping/README.md) resolves 206 inventory slots to 186 skeletal meshes. Twenty-one cranial and facial slots share the same surface. The mandible is separate. The [rig census](../tools/rig/README.md) accounts for all 2,164 meshes through 218 rigid attachments including teeth, 1,922 weighted meshes, 22 helper-parented meshes and two indirectly attached linings. The 532 armature bones, 486 archived nodes and [165 editable controls](../research/reference/PSN511-motion/checks/controls.csv) describe different levels of that system.

For a walk comparison include all 615 muscle and tendon meshes, the 100 viscera, vascular, lymphatic, neural and supporting layers. Retain the armature in the evaluation even when bones are hidden for inspection. The earlier tissue study records interpolated skeletal weights and shared spine weighting for liver and stomach. These provide movement without independently modelling muscle activation, pressure, blood flow or organ function.

### Fat, skin and eyes

The [earlier skin study](life-course.md) used a default of 18%. The assembled reference uses 12%. In the local 12 → 32% REST sample, four evaluated meshes changed position. Maximum displacement was 64.17 mm on skin, 64.17 mm on the subcutaneous envelope and 2.02 and 1.99 mm on the two marginal linings. All 204,380 active guides moved. These are model displacements from a fixed-pose comparison. Recheck the result under load and during motion before combining states.

The gaze controller uses degrees. Horizontal requests combine with opposite convergence signs per eye. The builder divides both axes by the larger of one and the normalised elliptical radius. Horizontal limits are 54.4° and 53.3° by direction, vertical limits 47.3° up and 59.5° down. A slider endpoint can exceed the resolved rotation. The [margin samples](../research/reference/PSN511-registration/margins.csv) include neutral frame 240, horizontal frames 256 and 273, vertical frames 291 and 310, and convergence frame 351. Keep the [known contact findings](anatomy.md) visible in regression results.

### Earlier branches and missing evidence

The undead gait and patina belong to a separate creative branch. The 16-second assembly film combines five scene passes and a timed composition change. Its camera, lighting, privacy treatment and timing do not establish live behaviour in the reference scene. Store these as optional presentation tracks.

No reviewed source establishes a subject-specific ageing, diet, UV, scalp-growth or injury response model. Treat those as new work with separate validation. The [research archive](../research/README.md) distinguishes English archaeological evidence from modern comparative tissues and reconstruction assumptions.
