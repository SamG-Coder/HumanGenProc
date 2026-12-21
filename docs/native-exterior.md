# Covered rest export for a native renderer

Use this opt-in command to evaluate one English preset from the public Full bake on a local GPU. It reads the same preset, assembly pages, material inputs, eye surfaces and groom as Studio. It writes an evaluated rest surface for fitting and ray tracing. No browser service, private recording, motion capture, skeleton or internal tissue export is required.

The model and its adaptations have separate terms from the software. Keep the [model credit and licence](alpha-provenance.md#model-credit) and the release notices with local adaptations. Never publish a local package or an uncovered preview. Generated HGE files are ignored by Git.

## Reproduce a fitting

Stage the [verified public alpha](../release/alpha.json) using the Pages verification procedure. From the repository root, with the verified site in `.local/site/HumanGenProc`, run

```sh
cargo build --release --locked -p human-host --features native-exterior --bin export-exterior
target/release/export-exterior .local/site/HumanGenProc/assets/bake 1 .local/english-01.hge --short-cover
```

Use selectors 1 through 10. The last flag is optional. Without it the original fitted cover is retained. With it the same protected fitting shell has shorter closed cuffs. The additional visible leg surface interpolates between the public leg boundary and the lining. It uses no hidden skin data. The lining is mandatory in both cases. Keep the liner with the body even if you add your own garment over it.

Each export needs a new file. Delete your own generated file to undo the operation. The command rejects missing or unrecognised inputs and removes an incomplete output on error or stack unwinding. A stopped process can leave a partial file. Verify the whole stream before publishing a mesh or presenting a frame. Preset 11 should fail without an output. A second export to the same path must fail without touching that file.

## HGE2

The current native implementation is little-endian. Distances are metres, Y is up and +Z faces the front of the figure. Keep local winding on import.

| Record | Data |
| --- | --- |
| File | Four bytes `HGE2`, u32 seed, u32 draw count, f32 stature delta in metres |
| Draw | u32 layer bit, vertex count, index count and flags. Bit 0 marks the optical pass and bit 1 adds UVs |
| Vertex | Twelve f32 values. XYZ and material number, normal and coefficient, linear RGB and roughness |
| Triangles | Draw-local u32 indices in triples |
| Optional UV | Two f32 values per vertex after the indices. The pair (-1, -1) selects vertex shading |
| Footer | u32 width and height, currently 1024 by 8192, then two RGBA8 words per texel in row order |

Layer zero is the opaque fitted shell. T09 is the skin. Keep the eye, optical and fibre pages in addition to T09. Do not render or index a zeroed material. Reject missing surfaces, invalid indices, non-finite inputs, partial maps and unrecognised versions. For skin maps, reject crossed chart boundaries, keep the base shading where a projected region is hidden and leave uncharted triangles plain. Map RGB is the sRGB encoding of half the linear pigment multiplier. Decode, multiply by two and modulate the vertex pigment. Its alpha stores absolute roughness. The second word stores a tangent normal remapped from [-1,1] to [0,1].

The coefficient carries the nail mask on skin, the adjoining medium on a corneal interface, or a signed physical radius on a paired fibre. A fibre stores its tangent in the normal field. Reconstruct camera-independent sections along the guide for secondary rays. Preserve the separate wet lid return. Never use the viewport ribbon as a transparent hole through the head.

## Scope of the fit

The export applies bounded contour and pigment adjustments in the registered rest frame. These are rendering choices, not new measurements of the subject. Skin details, local nail coordinates, upper-limb and foot projections, and contact shaping are reproducible from the public data. The tiny fold correction operates only on inverted fans below the head. It preserves vertex order, limits movement to 2 mm, and rejects residual inversions in the touched neighbourhood. UV seam duplicates share positions.

This is a rest export. Validate motion, eye focus, garment collision and secondary rays in the receiving renderer before accepting it for animation. A generated image can guide a visual review but cannot establish anthropometric accuracy.
