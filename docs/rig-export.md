# Reference rig export

Import the downloaded GLB through **File → Import → glTF 2.0** in Blender. Inspect the armature in the Outliner and the **Rest axes** loose edges in the viewport. Blender infers bone display lengths and orientation. Use the edge endpoints to inspect the archived heads and tails. Loose edges have no surface for a beauty render.

The [public motion archive](../research/reference/PSN511-motion/checks/nodes.csv) records 247 joint helpers, 218 mesh attachment axes and 21 region helpers. The [rig census](../tools/rig/README.md) confirms their parentage within the 532-bone reference. The export includes those 486 records only. Each joint origin is its archived head. The local axes remain parallel in rest because the archive omits roll. Each guide has two vertices with unit weight on that joint. Blender millimetres (x, y, z) become glTF metres (x, z, −y) divided by 1000.

This is a fixed reference. Studio settings have no effect. The file contains no body surfaces, anatomical skin weights, animation, control properties, constraints or drivers. See [research provenance](../research/README.md) for reconstruction assumptions and source credits.

## Reproduction

The [build script](../crates/assembly/build.rs) keeps the axis names, kinds, parents and coordinates from the checked-in CSV. It drops the unused region labels and notes. The browser [creates the GLB](../crates/host/src/rig_export.rs) locally from these records. The [download audit](../scripts/zero_download.py) counts the retained CSV as embedded model data. The tests reopen the binary, compare all 486 axes with the archived records and check the exact digest of the original browser export.

~~~sh
cargo test --locked -p human-host --lib rig_export
~~~

A Blender 5.2.1 LTS default import produced 486 armature bones and 486 edges. All parent names matched. The maximum distance from archived positions across bone heads and both guide endpoints was below 0.00014 mm. This checks numerical transfer only. Anatomical accuracy and animation behaviour remain unverified.
