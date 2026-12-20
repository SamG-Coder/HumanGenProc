# Blender render-level mesh supplement

The saved assembly has **457 Catmull-Clark modifiers enabled only for rendering**. Their viewport setting is disabled at level zero. The render level is one with limit surface disabled. The original [assembly export](../assembly/README.md) correctly represents the viewport. Treating it as render geometry loses 11,478,080 triangles.

| Layer | Modified meshes | Extra vertices | Extra triangles |
|---|---:|---:|---:|
| Muscles and tendons | 374 | 4,988,610 | 9,976,830 |
| Heart and vessels | 8 | 67,416 | 134,245 |
| Viscera | 75 | 685,037 | 1,367,005 |
| Total | 457 | 5,741,063 | 11,478,080 |

At the original rest pose the supplemented assembly contains 2,164 meshes, 12,471,853 vertices, 15,893,563 polygons and 24,886,457 triangles. The other 22 anatomical layers retain their base geometry. Some extraocular muscles are affected. The skin and ocular globe meshes are unchanged by this particular fix.

## Verification

Run the base export first. With the same private BlenderCLI and study directory as the [reference freeze](../reference/README.md), run these commands from the repository root.

~~~powershell
& $env:BLENDERCLI_EXE tools/quality_mesh/export_render.py "$env:STUDY_DIR/Groom.blend"
if ($LASTEXITCODE) { throw "Render geometry extraction failed" }
python tools/quality_mesh/verify.py .local
~~~

For public CI use the summary and synthetic corruption tests.

~~~sh
python tools/quality_mesh/verify.py
python -m unittest discover -s tools/quality_mesh
~~~

The script checks source hashes, render visibility, modifier visibility and subdivision settings. It mirrors the render levels on the in-memory viewport dependency graph only. Every affected modifier is last in its stack. The output must have one quad per incoming polygon corner, two triangles per quad and the original material slot layout. Two BlenderCLI processes reproduced both [recorded hashes](baseline.json). No scene is saved.

The local render.json lists replacement records in ascending base mesh index. The local render.bin stores each record as world-space float32 XYZ positions in study millimetres, uint32 triangle triples, uint32 source polygon indices per triangle, uint32 material slots per polygon, then float32 world normal triples per vertex. All fields are little-endian. Eight Blender normals in the muscle layer are zero and need a fallback direction during shading. Keep all geometry files private.

## Limits

This tests evaluated geometry under matched modifier settings. It does not invoke Cycles or compare shaded pixels. The skin and adipose meshes have corner-domain normals. Their exact corner splits are outside this supplement. Across the original inventory, 1,922 objects have an assigned material with a linked bump node. The count identifies shading work to investigate, not vertex displacement. No active material output had its displacement socket linked. Match the correct pose-specific subdivision data before rendering moving tissues. Never reuse a rest-pose replacement for a deformed muscle.
