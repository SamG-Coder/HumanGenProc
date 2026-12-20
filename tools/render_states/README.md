# Render subdivision on moving anatomy

Run the [rest render export](../quality_mesh/README.md) and keep the matching base assembly and state registry. Capture uses the same pinned BlenderCLI executable and original Groom.blend in a disposable background process.

```powershell
& $env:BLENDERCLI_EXE tools/render_states/capture.py "$env:STUDY_DIR/Groom.blend"
if ($LASTEXITCODE) { throw "Render state capture failed" }
python tools/render_states/verify.py
python -m unittest discover -s tools/render_states
```

The extractor evaluates the original final level-one Catmull-Clark modifiers after upstream deformation. It intersects the changed mesh indices from the base state registry with the 457 render-subdivided meshes. The 12% rest-composition gaze poses use frames 351, 256, 273, 291 and 310 for convergence, left, right, up and down. Walk frames 1, 18 and 35 switch the armature to POSE as in the [motion capture](../motion/README.md). Fixed-fat overrides in this reference do not intersect the render-subdivided subset.

Blender kept the same polygon loops, face assignments and material indices. Some deformed quads changed their internal diagonal. Holding the original triangle indices fixed would reproduce different surfaces. The extractor records every triangle change after checking each replacement belongs to the same original quad.

| State | Upgraded meshes | Replaced triangles |
|---|---:|---:|
| Converge | 12 | 10 |
| Left | 12 | 40 |
| Right | 12 | 44 |
| Up | 16 | 80 |
| Down | 16 | 172 |
| Walk 1 | 457 | 1,066 |
| Walk 18 | 457 | 1,096 |
| Walk 35 | 457 | 1,008 |

The private .local/render_states/index.json lists subsets and hashes. Each state file contains positions in canonical metres then unit normals in canonical axes per mesh, little-endian f32 XYZ triples. Zero normals in the source stay zero. The trailer repeats a mesh index and replacement count followed by that many triangle index and three vertex index records, all little-endian u32. Mesh and triangle indices are strictly increasing within each list. Start each state from the rest topology. Do not stack these trailers across states.

The three movement samples cost about 158 MiB each before compression. This captures discrete source geometry only. Interpolation, lighting and shader bump response need separate validation. Keep the binary files private.
