# Human capture codec

The native baker calls `encode(raw, layout)` once per file. The Rust browser host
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

All arithmetic on float fields operates on their integer bit patterns. The
encoder splits differences into byte planes. Each plane uses literals, a
constant byte, an LZ4 block or four interleaved range ANS states. The baker
selects range ANS only if it saves over 6.25% compared with the faster
alternative. The triangle pair predictor preserves non-matching corners
and odd trailing faces in their original order.

## Bounds

A frame contains an eight-byte version, a little-endian u32 raw length, a
payload and a little-endian XXH64 checksum of all preceding bytes. A payload
exactly as large as the raw length contains literal bytes. This caps expansion
at 20 bytes. The decoder rejects output above 128 MiB, blocks above 1.5 MiB,
more than 16,384 blocks, malformed plane lengths and incomplete streams.
A single scratch buffer serves all transformed blocks of a frame.

## Reproducing the checks

Run these commands from the workspace root. The benchmark takes an original
uncompressed bake directory and an optional directory containing the 20
individual composition files. The model stays private.

```text
cargo test --locked -p human-capture-codec
cargo build --locked -p human-capture-codec --release --target wasm32-unknown-unknown
cargo run --locked --release -p human-capture-codec --example benchmark -- .local/uncompressed/bake .local/fat
```

The native benchmark compresses each file once with generic LZ4 and once
with the capture codec. It compares all decoded bytes with the source on
three runs per codec. Each group reports the sum of per-file median decode
times, including allocation. Throughput uses raw decimal MB. File reads,
validation against the original, browser download and GPU upload are outside
the timers.
