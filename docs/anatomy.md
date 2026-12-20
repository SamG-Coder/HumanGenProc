# Anatomy reference and port checks

[Anatomy measurements](../research/anatomy.csv) records numerical observations from different stages of the Blender study. Local source keys are relative to the study's out directory. Some upstream audits are included under research/reference. The rows do not describe one simultaneous render. A scope and metric together identify one row.

## What the reference supports

- **Excavation.** The [Cambridge catalogue](https://pmc.ncbi.nlm.nih.gov/articles/PMC9580237/) reports an estimated stature of 173.98 ± 3.27 cm and approximately 95% skeletal presence for PSN 511. Facial bones were truncated. Neither figure measures surface coverage. The preliminary 206 slots are an inventory template. The later model groups the cranium and face into one mesh each. Track evidence per slot even when several slots share a mesh.
- **Soft tissues.** The comparative model uses [Z-Anatomy](https://github.com/Z-Anatomy/Models-of-human-anatomy) by Gauthier Kervyn and contributors, derived from [BodyParts3D](https://pmc.ncbi.nlm.nih.gov/articles/PMC2686534/) by Kousaku Okubo and colleagues at DBCLS. Its modern Japanese reference and the English archaeological record must remain separately identifiable after fitting. Keep the adapted atlas under its applicable CC BY-SA 4.0 terms outside the MIT code distribution. This inventory contains counts only.
- **Registration.** A smoothed radial basis function fitted 169 skeletal and end-region controls plus 52 surface controls. The 0.76 mm median and 4.76 mm maximum residuals describe those same controls before sampling on an 8 mm grid. Measure withheld landmarks separately before assigning regional confidence.
- **Body composition.** Each rest_volume metric gives the input fat percentage. The 12–32% sweep assumes constant lean mass and an estimated 12% baseline. The recorded litres describe the outer volume. The sweep cannot establish where fat belongs. Compare regional thickness separately, including the orbit and ear, before accepting a distribution.
- **Eyelids.** The [blink study](https://api.repository.cam.ac.uk/server/api/core/bitstreams/967eaa0e-abdb-4690-b8d9-f20b00b1f1e8/content) pooled 11 men and 14 women aged 25–63. Its standard error describes the mean. The fitted left and right openings reproduce that target within 0.01 mm. This provides no individual scan or ancestry inference. The atlas index lacks dedicated conjunctiva and eyelid surfaces despite containing tarsal plates and muscles. Both added lining layers are estimates.

## Regression cases

The hair-eyes mesh audit counted 2,164 objects, 6,730,790 vertices and 11,302,331 faces. Count curves and helpers separately. One adipose object and 615 muscle and tendon objects describe mesh organisation only. Check named regions and attachments before inferring independent controls.

The corner audit sums intersecting pairs for each bulbar contact partner across both sides and six frames. Even with zero recorded margin error, the medial rectus alone returned 3,931 pairs. Pairs can recur. Inspect depth, connected patches and pose continuity to separate intended interfaces from penetration. Test the nasal and temporal corners, eye closure and lateral gaze in an all-layer scene. Preserve a failure case for unwanted skin bridges over openings and lost ear folds after voxelisation.

## Rust parity protocol

1. Freeze one licensed local Blender revision per fixture. Hash its inputs, record modifier order, rest matrices and frame rate, and assign stable anatomical IDs independent of names and mesh order. Map each slot to zero or more mesh regions. Report unassigned slots explicitly.
2. Export local reference coordinates in millimetres with declared axes, handedness and transforms. Apply one tested conversion on import. Check left and right landmarks and round-trip a known length before evaluating fit.
3. Run the same seed, pose and layer set in Blender, native Rust and WASM. Compare ordered topology and per-vertex displacement where correspondence exists. For remeshed surfaces report bidirectional surface distances, landmark residuals and signed volumes separately. Never infer vertex parity from matching counts.
4. Reject missing enabled layers, invalid transforms, nonfinite values and unexplained changes in contact partners. Record maximum and percentile errors by region. Define tolerances from repeated source evaluations before grading the port. Keep anatomical review independent of numerical parity.
5. Publish aggregate errors and synthetic regression fixtures only after review. Keep scans, donor records and adapted meshes outside the public test bundle.
