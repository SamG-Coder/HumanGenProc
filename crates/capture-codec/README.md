# Human capture codec

The native baker calls `encode_pages` for static geometry and
`encode(raw, layout)` for editable fields and composition corrections. The Rust browser host
calls `decode(frame, expected_size)` with an independently verified byte count.
Each frame is self-contained. Decoding a requested anatomy layer or preset
requires no previous frame. Verify the decoded SHA-256 against the trusted
manifest before publishing a GPU buffer or applying a composition.

## Lossless predictors

| Stream | Reversible representation |
| --- | --- |
| 24-byte GPU vertex | XYZ bit differences, packed byte differences, red and blue relative to green |
| 16-bit triangle indices | Distance from the next new vertex ID, or four corners plus two residuals per triangle pair |
| XYZ positions and weights | First or second differences of the original 32-bit words |
| Scalar words | First differences of the original 32-bit words |
| Gaps, padding and other data | Original bytes |

For ordinary capture blocks, arithmetic on float fields operates on their integer bit patterns. The
encoder splits differences into byte planes. Each plane uses literals, a
constant byte, an LZ4 block or four interleaved range ANS states. The baker
selects range ANS only if it saves over 6.25% compared with the faster
alternative. The triangle pair predictor preserves non-matching corners
and odd trailing faces in their original order.

## Procedural surfaces

`HGPMES02` stores one or more GPU pages in their original order. The
decoder also reads `HGPMES01` with its original modes and no flags. Each
page has a vertex count, an unpadded index byte count and a mode. For
irregular topology, the baker selects the shortest of the two index
codes above and the [shared edge code](src/surfaces/adjacency.rs).
Mode 3 uses one tag per triangle. Zero introduces three explicit corners.
Values 1 through 252 choose a reversed edge in one of 28 recent triangles
and one of three output rotations. Only the third corner is transmitted.
Tags 253 through 255 and references before the first face are invalid.

For subdivided regions, three parent IDs, edge
reuse and three diagonal flags generate six triangles. Where a page
boundary interrupts first-use numbering the program retains explicit
local IDs or literal triangles. The decoder uses the original coarse
positions to compute face centres, edge points and updated corners.
Signed corrections preserve the exact float bits.

Bit 7 selects [rigid reconstruction](src/bones.rs) on ordinary triangle
pages. The decoder derives neighbouring points in original index order,
extends patch edges and applies mixed differences where adjacent
cross-sections agree. The first coordinate triple remains literal. Every
subsequent point gets a signed correction to its predicted float bits.
The encoder visits these points backwards to keep the inputs intact.

Bit 6 selects [tissue material reconstruction](src/materials.rs). A fixed
ivory value or one of 16 ramp profiles replaces the RGB path. A profile,
scalar colour coordinate and small signed corrections reproduce the
quantised samples. The ramp code operates independently of the geometry.
It preserves exceptions such as optical materials directly. Bit 5 selects
the compact material layout. For procedural subdivided pages, bit 4
selects [grain reconstruction](src/surfaces/grain.rs) from the control
cage and parent faces. The shader receives the corrected instruction
and evaluates the [tissue profiles](../../docs/procedural-materials.md)
during upload. The page digest covers the decoded instructions before
the GPU evaluates them.

The decoder computes vertex normals on triangles or quad pairs and adds
byte corrections. The SHA-256 of each final page group must match the
raw reference renderer. A draw has at most 65,536 vertices and 1.5 MiB of
indices. The bone transform needs up to 432 KiB of temporary storage.

## Editable anatomy

At `cfa140a` the browser decodes the capture frame and the
[assembly crate](../assembly/src/editable.rs) restores its contents in
place. The compact file occupies 12,007,346 bytes. The restored
`HGPEDIT1` buffer occupies 59,703,130 bytes and must match its pinned
SHA-256 before use. The reader supports the original capture and three
recipe revisions.

| Recipe | Reconstruction added |
|---|---|
| `HGPEDR01` | The [texture pass](../assembly/src/editable/texture.rs) regenerates five skin fields and both adipose colour arrays. The [geometry pass](../assembly/src/editable/generate.rs) restores four editable meshes including the adipose rim and ocular grids. |
| `HGPEDR02` | The [driver pass](../assembly/src/editable/drivers.rs) predicts vascular response, pulse lag and orbital falloff from rest coordinates and lid margins, then restores their exact bits. |
| `HGPEDR03` | The [groom pass](../assembly/src/editable/groom.rs) reconstructs guide attachments, positions and radii after restoring skin geometry. |

### Rest groom

The rest inventory contains 204,380 strands with 1,433,542 points in
19 populated regions. Three dormant beard regions have no rest samples.
Their activation data ships separately. The raw guide banks occupy
27,841,792 bytes, including attachment triangles and weights.

Each strand stores the ID of one ordered triangle on the T09 skin. Two barycentric weights
predict the third. The restored weights and skin vertices predict the
root. Seven-point body guides use a curve with linear, quadratic,
sine and cosine terms relative to the root. Nine-point brows and
ten-point lashes use cubic continuation. Each prediction uses the
previously corrected samples. Radius follows a shared taper from
the root to 3.5% at the tip.

The encoder stores differences between the original and predicted
32-bit float words, grouped by sample position within each region.
The decoder adds the differences back with wrapping integer arithmetic.
This preserves the exact words, including signed zero. A root more than
one micrometre from its attachment or a non-root radius more than four
representable float steps from the prediction fails validation. Those
bounds check the predictor. All corrections within the bounds are applied.

The compressed editable file fell from 19,283,362 bytes with `HGPEDR02`
to 12,007,346 with `HGPEDR03`, a 37.73% reduction. The file still
contains per-strand bindings and corrections. [Shared ribbon indices](../../docs/studio-performance.md#hair-ribbon-buffers)
reduce GPU storage separately.

### Composition changes

`HGPRCP01` precedes an ordinary capture frame containing signed
corrections for a specific composition. The assembly crate reconstructs
the four surfaces before attaching the guides. A final digest check binds
the resulting coordinates to the requested percentage. Earlier absolute
captures remain readable. See the [measurements](../../docs/studio-performance.md)
for transfer sizes and edit timings.

## Shared files

The private server resolves a 12-byte viewport reference only to an
allowlisted `full-NNN.bin` file, in the same bake directory, in one hop.
The baker requires both decoded streams to pass their independent checks
and the two encoded files to compare equal before sharing. This reduces
installed size. The browser still fetches and verifies its selected level.
Raw audit bakes retain standalone files.

## Bounds

A capture frame contains an eight-byte version, a little-endian u32 raw length, a
payload and a little-endian XXH64 checksum of all preceding bytes. A payload
exactly as large as the raw length contains literal bytes. This caps expansion
at 20 bytes. The decoder rejects output above 128 MiB, blocks above 1.5 MiB,
more than 16,384 blocks, malformed plane lengths and incomplete streams.
A single scratch buffer serves all transformed blocks of an ordinary capture frame.

## Reproducing the checks

Run these commands from the workspace root. The benchmark takes an original
uncompressed bake directory and an optional directory containing the 20
individual composition files. The model stays private.

```text
cargo test --locked -p human-capture-codec
cargo build --locked -p human-capture-codec --release --target wasm32-unknown-unknown
cargo run --locked --release -p human-capture-codec --example benchmark -- .local/uncompressed/bake .local/fat
```

The benchmark exercises the original capture predictors. Run the [studio baker](../../README.md#standalone-studio) for procedural geometry and composition measurements. The native benchmark compresses each file once with generic LZ4 and once
with the capture codec. It compares all decoded bytes with the source on
three runs per codec. Each group reports the sum of per-file median decode
times, including allocation. Throughput uses raw decimal MB. File reads,
validation against the original, browser download and GPU upload are outside
the timers.
