# Whole assembly rig census

The [summary](baseline.json) is a static audit of the [frozen Groom scene](../reference/README.md) at frame 240 in REST. Two fresh BlenderCLI processes produced the same census digest. No Blender scene was saved.

| Attachment | Meshes | Observation |
|---|---:|---|
| Direct bone parent | 218 | The 186 skeletal meshes and 32 teeth have 218 distinct bone parents. See the [slot map](../mapping/README.md). |
| Armature weights | 1,922 | All 2,421,607 source vertices in these meshes have positive influence from at least one deform bone. Sums are within 0.0001 of one. |
| Parent through helper | 22 | The left and right globe helpers are parented to Cranium, with separate rotation drivers. |
| Indirect references | 2 | Marginal conjunctiva surfaces reference other attached objects through geometry nodes. Their motion is unverified. |

The four classes account for 2,164 meshes. No anatomy mesh lacks a candidate attachment. The two indirect meshes have no direct bone parent or armature weights. Object Info references alone cannot prove that geometry follows the targets. The weighted count uses original mesh vertices before modifiers, so it will differ from the rendered vertex count. Hair uses separate surface anchors checked by the reference freeze.

Of 532 armature bones, 218 have deform enabled. All 486 archived node names resolve with matching parents. The largest rest head or tail difference from the archived coordinates is below 0.000062 mm in armature space. The 165 archived control properties have matching min, max and default within 0.00001 in each property's units and at least one driver variable reference each. The rig has 549 driver channels and two pose-bone Copy Rotation constraints. This does not establish that driver paths execute correctly, joint limits are anatomically sound, or animated contact and deformation match. Compare evaluated motion before enabling any movement in a port.

## Reproduction

Run from the repository root with a fresh ignored output directory. The private census contains rest matrices, parent IDs, driver wiring, attachment classes, modifier stacks and per-object weight summaries. It excludes per-vertex weights and cannot reconstruct skin deformation by itself. Treat driver expressions as data and never execute imported strings.

```powershell
python tools/rig/verify.py
python -m unittest discover -s tools/rig
& $env:BLENDERCLI_EXE tools/rig/audit.py "$env:STUDY_DIR/Groom.blend" .local/rig/run1
if ($LASTEXITCODE) { throw "Rig census failed" }
python tools/rig/verify.py .local/rig/run1
```
