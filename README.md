# HumanGenProc

HumanGenProc is a Rust and WebGPU project for procedural adult male characters. The default local studio opens the whole Blender assembly after age confirmation. A native viewer shares the renderer. Both use opaque blue coverage.

**Current build** - Inspect 25 mesh layers and 22 groom regions, orbit the camera, isolate anatomy and switch between 29 evaluated states. The web studio exposes inspection and view commands where WebMCP is available. The earlier chin trim and undo fixture remains separate. Continuous animation, combined controls and full Cycles material reproduction are still open.

Start with the [local build and audit](docs/whole-model.md), [feature map](docs/feature-map.md), [source review](docs/provenance.md) and [delivery plan](PLAN.md). The public clone includes source, research tables, aggregate checks and test fixtures. The original Blender scene and extracted anatomy require separate rights and remain private.

| Design | Key question |
|---|---|
| [Anatomy](docs/anatomy.md) | Which surfaces are measured, fitted or estimated? |
| [Rendering](docs/rendering.md) | How will a 12.47 million vertex render assembly fit on the target hardware? |
| [Editor](docs/editor.md) | How do sliders, age confirmation, opaque blue coverage and export work together? |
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
