# Full Blender assembly pack

Run the [reference freeze](../reference/README.md) first. From the repository root, with the same environment variables and trusted BlenderCLI binary, run the following. Only the last command works on a public clone without the original inputs.

```powershell
& $env:BLENDERCLI_EXE tools/assembly/export.py "$env:STUDY_DIR/Groom.blend" .local/freeze/run1/mapping.json
if ($LASTEXITCODE) { throw "Full assembly extraction failed" }
python tools/assembly/check_pack.py
python -m unittest discover -s tools/assembly
```

The exporter checks original file hashes before and after running. It writes only to ignored local storage. Keep the raw pack private and outside the web root. It contains the complete evaluated surfaces including concealed anatomy and adapted third-party assets. Consult [source rights](../../research/README.md) before any new use. A renderer must independently enforce opaque coverage for all views.

## Measurements

Two independent BlenderCLI runs against the pinned mapping at frame 240 in REST produced byte-identical output. Mesh payloads occupy 340,512,836 bytes. Curve payloads add 27,841,792 bytes. The total binary size is 368,354,628 bytes.

| Local file under .local/assembly | SHA-256 |
| --- | --- |
| manifest.json | 2dd71cced6cf3a290a1811c14e5ecb59987b24a6699c2244ec39f8f57289c573 |
| data.bin | 6d736008c52b9eaea37b199f884558e391c7cff5d9291b943415e8ecc8b53895 |

The snapshot includes all 25 anatomical layers, 2,164 evaluated meshes, 6,730,790 vertices, 11,302,331 polygons, 13,408,377 triangles and 2,820 material slots. All 22 groom regions appear in the manifest. Cheeks, Jaw and chin, and Upper lip have zero active strands in the saved reference. The remaining 19 contribute 204,380 curves and 1,433,542 points. Keep zero-length regions at their actual offsets.

## Version 1

The JSON header identifies source, mapping and payload by SHA-256. Names preserve source spacing and case. Mesh records come first, followed by hair in manifest order. Each offset is an absolute byte offset from the start of data.bin. All arrays are contiguous, little endian and unpadded. Positions are world-space millimetres in Blender study axes, before the Rust basis conversion. All indices start at zero.

| Mesh arrays in stream order | Type and count |
| --- | --- |
| World coordinates | f32 triples × vertices |
| Local vertex indices | u32 triples × triangles |
| Original local polygon index | u32 × triangles |
| Material slot index into this record's materials | u32 × polygons |

| Hair arrays in stream order | Type and count |
| --- | --- |
| Guide coordinates in strand-major order | f32 triples × strands × points |
| Radii in millimetres | f32 × strands × points |
| Ordered indices into the outer skin vertex array | u32 triples × strands |
| Barycentric weights | f32 triples × strands |

Each active region has a fixed number of points per strand. The extractor rejects scaled groom transforms and changed geometry fingerprints. Materials preserve assignments and names. Shader graphs, textures, helper objects, rig animation, inactive candidate pools and hidden time samples are outside this static format. A matching hash establishes repeatability for this build and pose only.
