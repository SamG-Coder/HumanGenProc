# HumanGenProc

**[Open the WebGPU alpha](https://samg-coder.github.io/HumanGenProc/)** · [Try a character](https://samg-coder.github.io/HumanGenProc/#seed=838865) · [Run the public package locally](docs/pages.md) · [Credits and licences](docs/alpha-provenance.md)

HumanGenProc is a Rust and WebGPU studio for designing adult male characters. Rust handles the browser editor, model changes, WebMCP commands, export, compression and local server. The web page uses HTML, CSS, a JavaScript loader and generated WebAssembly bindings. The native viewer shares the renderer. Body views use fitted opaque boxer briefs. Skeleton and Bones & muscles reveal the full pelvis and thighs. See the [Blender registration and depth study](docs/leg-registration.md).

## Browser alpha

The website loads a character directly from GitHub Pages. Choose a preset on the left, edit the character on the right and use the camera menu to inspect hands, feet or the face. Use **Rig** to open the mouth or move the jaw. The [532-joint rest skeleton and source bindings](docs/rest-rig.md) are separate downloads. The public alpha keeps the original head and skin and reconstructs the fingers, toes, nails and lips using the registered anatomical inputs.

The alpha offers 23 layers with internal geometry loaded on demand. The recorded animation stays local. Three anatomy groups remain outside the public build pending component review. [Public release checks](docs/pages.md) cover both detail levels, the asset list and the publication workflow.

## Local Studio

The browser opens the **Exterior** view at the selected detail level. The first frame contains the skin, hair, fitted briefs and eyes. Body fat changes the outside shape even with internal anatomy hidden. In **Layers**, choose individual tissues, Skeleton, Bones & muscles, Organs or Full assembly. The last complete view stays on screen while the requested geometry loads. A detail change starts a new renderer. Changing a seed reuses the canvas and device.

**Design** changes 40 skull and face controls, pigmentation, eye colour, grooming and garment style. The original face is the neutral setting. **Motion** previews Walk, Idle and Look, with pause, scrubbing, speed and loop controls. Return to Design to restore the rest pose. The hybrid studio streams the [recorded walk](docs/recorded-walk.md) from the original skeleton on first use. Switch between Skeleton and Exterior in Layers to inspect the same pose. Idle and Look use authored previews. Motion previews leave the reference rig export unchanged.

Open `#reference` for the original character in Exterior or `#assembly` to check all 26 layers. Use `#seed=838865` to replay one preset.

## Procedural surfaces

The [material pipeline](docs/procedural-materials.md) reconstructs tissue grain in a WebGPU compute pass and skin, fat and eye fields in Rust. It includes an optional calibration for numerically sensitive normals, a [Blender reference](docs/surface-reference.md) and a browser comparison across 79 views. For repeat bakes, a [material controls archive](docs/procedural-materials.md#compile-material-controls) replaces three sampled tables. The [measured build](docs/studio-performance.md#integrated-build-at-cfa140a) still uses private geometry, guide attachments and exact corrections.

The [procedural anatomy experiment](docs/generated-anatomy.md) builds 200 skeletal meshes in Rust and keeps the original skull. It reduced model transfers from 91.63 MB to 52.38 MB on a fresh Full visit. Median local opening time increased from 2.46 s to 26.12 s. The experiment is opt-in while CPU cost and the remaining model inputs are addressed.

## Hybrid browser build

Use [the hybrid builder](scripts/build_hybrid.py) for the smaller initial download. It needs the calibrated private study files and the [verified walk table](docs/recorded-walk.md#rebuild-the-private-recording). Pass `--walk path/to/walk.bin` to reuse that table from an installed split studio. To reuse an installed generated package with the registered head, run the following from the checkout after installing the Rust WebAssembly target and wasm-bindgen CLI as below.

~~~powershell
python scripts/build_hybrid.py .local/hybrid --from-bake .local/column-lto
.\.local\hybrid\human-studio-server.exe
~~~

The [browser measurements](docs/exterior.md) distinguish the application, the first visible character and the optional anatomy. The hybrid host reconstructs the groom and three skeletal layers in Rust. It preserves the original cranium. The full legacy streams remain in the installed package for compatibility and full-assembly checks.

## Standalone studio

Start with the original verified private archive at `.local/runtime/model.hgp`. See [the source build](docs/whole-model.md) if you need to capture it. Use a **new output directory** for each bake. From the repository root on Windows, run these commands with Rust installed.

~~~powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo build --release --locked --target wasm32-unknown-unknown -p human-host --lib
wasm-bindgen --target web --out-dir apps/web/pkg target/wasm32-unknown-unknown/release/human_host.wasm
cargo build --release --locked -p human-studio-server
cargo run --release --locked -p human-studio-bake -- .local/runtime/model.hgp .local/studio
.\.local\studio\human-studio-server.exe
~~~

Open the printed loopback address in a WebGPU browser. You can copy the entire ignored `.local/studio` directory to another trusted machine with the same OS and architecture. It contains the Rust server, browser files and compressed private data. Running the installed studio requires no source archive, Blender, Python or Rust installation. Keep both model archives and all baked files private.

To refresh the web app after a code change, rebuild the WebAssembly and bindings above, then run `cargo run --release --locked -p human-studio-bake -- --web-only .local/studio`. Stop the old server first if you also rebuilt its executable. For smaller model files, bake a fresh directory with the current baker and server. A web-only refresh derives a separate eye stream from the original verified pages and preserves the source files.

The browser studio opens directly into the editor. No age confirmation or local storage is required. Use [seed replay](docs/seed.md) to restore a design, Shift-drag or middle-drag to pan and scroll to zoom. Design offers 21 evaluated body compositions from 12% to 32%, [estimated leaner builds and muscle area changes](docs/composition-preview.md), [segment-based height](docs/height-step.md), regional grooming and a dietary energy estimate. Animation is separate from these controls.

Full detail preserves 2,164 meshes, all 457 render upgrades and 22 groom regions. Rust generates over 13.77 million render triangles from their control meshes and rebuilds body-fat changes and hair attachments from the rest geometry. It also derives neighbouring bone surfaces, skin and adipose geometry, ocular linings and material fields in Rust. Exact corrections preserve seams and the original float bits. The [rest groom recipe](crates/capture-codec/README.md#rest-groom) reconstructs strand shapes and radii from skin attachments, curve predictors and stored corrections. The [layer audit](docs/layer-crosswalk.md) maps each visibility control to its source geometry and records which behaviours still depend on Blender. The [performance report](docs/studio-performance.md) covers the [lossless codec](crates/capture-codec/README.md), memory use, browser timings and image checks.

Start with the [local build and audit](docs/whole-model.md), [feature map](docs/feature-map.md), [source review](docs/provenance.md) and [delivery plan](PLAN.md). The public clone includes source, research tables, aggregate checks and test fixtures. The original Blender scene and extraction archives stay private. Only the reviewed static adaptation is included in the public release.

| Design | Key question |
|---|---|
| [Anatomy](docs/anatomy.md) | Which surfaces are measured, fitted or estimated? |
| [Rendering](docs/rendering.md) | How will a 12.47 million vertex render assembly fit on the target hardware? |
| [Editor](docs/editor.md) | How do sliders, opaque boxer briefs and export work together? |
| [WebMCP](docs/webmcp.md) | How can an agent propose a haircut, pose or bake and recover from an invalid request? |
| [Grooming](docs/grooming.md) | How do regional growth, cuts, dye, brows and lashes stay attached? |
| [Life history](docs/life-course.md) | How do height, diet, fat, ageing and sun exposure affect a character? |
| [Motion](docs/motion.md) | How do joint limits, muscle paths and baked clips survive export? |

## Reproduce the public checks

With Python 3.10 or newer, run from the repository root. No downloads, Blender installation or third-party packages are required.

```sh
python scripts/check.py
python scripts/evidence_guard.py
python -m unittest discover -s scripts
```

The checks verify table hashes and internal consistency. They cannot validate anatomy, appearance or runtime performance. See the [research archive](research/README.md) for provenance, uncertainty and redistribution limits.

## Licence

[MIT](LICENSE) covers original software. The published adapted model carries [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Third-party sources and adaptations retain their own terms. Review the [contribution checklist](CONTRIBUTING.md) before adding code, measurements or assets.
