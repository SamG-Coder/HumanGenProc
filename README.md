# HumanGenProc

HumanGenProc is a Rust and WebGPU project for procedural adult male characters. The default local studio opens the whole Blender assembly after age confirmation. A native viewer shares the renderer. Both use opaque shorts.

## Standalone studio

Build the [verified model streams and WebAssembly app](docs/whole-model.md) once on the source workstation. Include the [beard pack](tools/beard_pack/export.py). Then run the following commands from the repository root.

```sh
python scripts/build_runtime.py
python .local/runtime/scripts/serve.py --runtime
```

Copy the entire ignored `.local/runtime` directory to use the studio on another trusted machine. From that directory run `python scripts/serve.py --runtime` with Python 3.10 or later and open the printed loopback address in a WebGPU browser. The standalone copy reads the 44 verified streams from `model.hgp`. It requires neither Blender nor the study folders. The archive contains private geometry and stays out of Git. The source repository alone cannot recreate it. Use `python scripts/build_runtime.py --web-only` to refresh a previously built app after recompiling WebAssembly.

Age confirmation persists for this browser origin when storage is available. Lock revokes it. Use [seed replay](docs/seed.md) to restore a starting configuration, and Shift-drag or middle-drag to pan. Body fat selects an evaluated shape on release. Height scales the whole assembly about the measured sole. Diet reports energy intake only. The separate garment follows the waist and thigh rims and remains visible across layer changes.

**Current build** - Inspect 25 mesh layers and 22 groom regions, orbit the camera, isolate anatomy and switch between 29 evaluated states. The web studio exposes inspection and view commands where WebMCP is available. The earlier chin trim and undo fixture remains separate. Continuous animation, combined controls and full Cycles material reproduction are still open.

Start with the [local build and audit](docs/whole-model.md), [feature map](docs/feature-map.md), [source review](docs/provenance.md) and [delivery plan](PLAN.md). The public clone includes source, research tables, aggregate checks and test fixtures. The original Blender scene and extracted anatomy require separate rights and remain private.

| Design | Key question |
|---|---|
| [Anatomy](docs/anatomy.md) | Which surfaces are measured, fitted or estimated? |
| [Rendering](docs/rendering.md) | How will a 12.47 million vertex render assembly fit on the target hardware? |
| [Editor](docs/editor.md) | How do sliders, age confirmation, opaque shorts and export work together? |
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

[MIT](LICENSE) covers original work. Third-party sources and adaptations retain their own terms. Review the [contribution checklist](CONTRIBUTING.md) before adding code, measurements or assets.
