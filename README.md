# HumanGenProc

A procedural adult male character editor planned around a shared Rust model, a TreeGen-style workspace, WebGPU and native rendering, and WebMCP controls for grooming and animation.

**Current status** · Planning and research archive. The repository includes the Blender study diagnostics and executable data checks. The Rust editor, renderer, agent bridge and website are still to be built.

Start with the [delivery plan](PLAN.md). The first integration test is a beard trim performed manually and through WebMCP, then undone on both hosts.

| Design | Key question |
|---|---|
| [Anatomy](docs/anatomy.md) | Which surfaces are measured, fitted or estimated? |
| [Rendering](docs/rendering.md) | How will a 6.73 million vertex reference fit on the target hardware? |
| [Editor](docs/editor.md) | How do sliders, age confirmation, opaque blue coverage and export work together? |
| [WebMCP](docs/webmcp.md) | How can an agent propose a haircut, pose or bake and recover from an invalid request? |
| [Grooming](docs/grooming.md) | How do regional growth, cuts, dye, brows and lashes stay attached? |
| [Life history](docs/life-course.md) | How do height, diet, fat, ageing and sun exposure affect a character? |
| [Motion](docs/motion.md) | How do joint limits, muscle paths and baked clips survive export? |

## Reproduce the public checks

With Python 3.10 or newer, run from the repository root. No downloads, Blender installation or third-party packages are required.

```sh
python scripts/check.py
python -m unittest discover -s scripts
```

The checks verify table hashes and internal consistency. They cannot validate anatomy, appearance or runtime performance. See the [research archive](research/README.md) for provenance, uncertainty and redistribution limits.

## Licence

[MIT](LICENSE) covers original work. Third-party sources and adaptations retain their own terms. Review the [contribution checklist](CONTRIBUTING.md) before adding code, measurements or assets.
