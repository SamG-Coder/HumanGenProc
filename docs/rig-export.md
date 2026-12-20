# Reference rig export

Import the downloaded GLB through **File → Import → glTF 2.0** in Blender. Inspect the armature in the Outliner and the **Rest axes** loose edges in the viewport. Blender infers bone display lengths and orientation. Use the edge endpoints to inspect the archived heads and tails. Loose edges have no surface for a beauty render.

The [public motion archive](../research/reference/PSN511-motion/checks/nodes.csv) records 247 joint helpers, 218 mesh attachment axes and 21 region helpers. The [rig census](../tools/rig/README.md) confirms their parentage within the 532-bone reference. The export includes those 486 records only. Each joint origin is its archived head. The local axes remain parallel in rest because the archive omits roll. Each guide has two vertices with unit weight on that joint. Blender millimetres (x, y, z) become glTF metres (x, z, −y) divided by 1000.

This is a fixed reference. Studio settings have no effect. The file contains no body surfaces, anatomical skin weights, animation, control properties, constraints or drivers. See [research provenance](../research/README.md) for reconstruction assumptions and source credits.

## Reproduction

Serve [rig-export.js](../apps/web/rig-export.js) and [rig-data.js](../apps/web/rig-data.js) together as ordinary JavaScript modules. Calling `exportRig()` returns a GLB Blob synchronously. No CSV request or server conversion is needed.

From the repository root, regenerate the checked-in module and verify the binary against every archived record.

```sh
python scripts/rig_data.py
node --test tests/rig-export.test.mjs
```

A Blender 5.2.1 LTS default import produced 486 armature bones and 486 edges. All parent names matched. The maximum distance from archived positions across bone heads and both guide endpoints was below 0.00014 mm. This checks numerical transfer only. Anatomical accuracy and animation behaviour remain unverified.
