# Complete assembly comparison

Run `cargo run --release -p human-compare` after [local assembly extraction](../../tools/assembly/README.md). Run `cargo test -p human-compare` for the public synthetic projection, rasterisation and regression tests. The replay reads the local assembly with the production Rust loader. It requires the pinned build of the original Blender study. No geometry or images are written. Standard output contains aggregate differences by layer and view. Check the exit status as well as the final pass field.

The [Blender baseline](../../tools/depth/baseline.json) provides 54 reference summaries at REST frame 240. The Rust comparison reconstructs the front and side views from canonical metre positions using an independent triangle rasteriser. Each anatomical layer is sampled in isolation, followed by the groom and a combined nearest-depth buffer. Hair samples represent control points only. The test also evaluates every active strand root against its weighted triangle on the imported skin.

| Check | Local run | Required |
|---|---:|---:|
| Evaluated meshes across 25 layers | 2,164 | Exact total and per layer |
| Vertices / source polygons | 6,730,790 / 11,302,331 | Exact totals |
| Triangles | 13,408,377 | Exact total and per layer |
| Groom regions / active guides / control points | 22 / 204,380 / 1,433,542 | Exact totals |
| Front / side combined occupied samples | 599,417 / 376,326 | Exact |
| Largest occupied count difference across all summaries | 0 px | 0 px |
| Largest occupied count difference within protected band | 0 px | 0 px |
| Largest minimum / median / maximum depth differences | 0.00000382 / 0.00057030 / 0.00002289 mm | Each ≤ 0.001 mm |
| Largest anchor residual | 0.00025719 mm | ≤ 0.001 mm |

The one-micrometre budget allows floating-point conversion noise near metre-scale coordinates. It is an engineering threshold for this regression. Dimensions and depth samples have no such anatomical precision. Pixel counts and depth percentiles can agree despite local differences. They do not prove pixel-by-pixel correspondence, material accuracy, animation, clinical accuracy or privacy protection on the GPU. The covered occupancy metric counts samples inside the existing audit band before compositing. Review rendering and output protection separately.
