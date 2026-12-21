# Loading the visible character first

The hybrid studio opens with the same mesh detail selected in the toolbar. Four visibility bits represent T09 skin, T11 ocular lining, T12 bulbar surfaces and hair. The eyes also need five optical draws from T07. A 71,718-byte file extracted from the verified source pages supplies those draws without loading the brain and nerves. When T07 is visible, the full layer supplies those surfaces exactly once.

**Body fat** still has all 21 evaluated compositions. The hybrid host checks and decodes the exterior rest stream before reading any composition. Normal edits apply only the T09 and T11 corrections, update the attached hair and fit the opaque boxer briefs. Selecting T02 requests its own rest template and the matching corrections for the active composition. The new shell is checked against the four-surface digest before use. Editing a visible T02 layer uses the original combined composition. A hidden T02 mesh is dropped on a subsequent composition edit. Its verified rest data can be reused.

**Layers** streams the required anatomy on first selection. A pending change preserves the last complete view and its camera. Verified static pages stay on the device for immediate reuse until the user changes detail or locks the editor. Changing the detail level replaces the device and reloads the committed selection. The loader limits concurrent compressed page reads to two, verifies each page, rejects duplicate deliveries and retains the original draw order. Source-generated Foot, Hand and Thorax pages are computed only on request. These generators run synchronously per group, so a first skeleton request may still pause briefly.

The first Walk request loads a separate [13,473,725-byte recording](recorded-walk.md). The original skeleton controls drive both the body and the anatomy views. In a bones-only view the renderer skips the body, its rest-space clipping volume and the fabric solve. Loading the walk does not force a download of any internal meshes.

## Local measurement

One full-detail Edge 159 trial on the fitted study reported the following decimal byte counts. Geometry includes unique WebGPU vertex and index buffers. It excludes frame targets, shaders, browser overhead and CPU storage. Model traffic is encoded response bodies during model loading in that trial, separate from application code and HTTP headers.

| Opening state | Initial model bytes | GPU geometry bytes | Drawn triangles |
| --- | ---: | ---: | ---: |
| Reference 12%, full assembly | 73,032,757 | 539,230,060 | 27,369,741 |
| Reference 12%, combined exterior | 3,952,295 | 79,673,868 | 2,826,489 |
| Reference 12%, split exterior | 3,545,486 | 79,673,868 | 2,826,489 |
| Seed 838865, split exterior | 4,166,184 | 92,561,052 | 2,781,585 |

Switching the split exterior from 12% to 32% transferred 804,454 bytes. A first T02 reveal at 32% required 393,393 bytes for the template, 394,873 bytes for the correction and 12,777,072 bytes of GPU geometry. Loading the full reference after the exterior retains the 242,496-byte eye subset for future use. The 42 split files occupy an extra 26,014,894 bytes on disk in addition to the original verified files. The strict zero-model-transfer test continues to fail by design whenever a model request is necessary.

## Reproduction

Run the hybrid builder in the [README](../README.md). Use a fresh output folder. Omit the source bake argument to build from the calibrated private material controls archive. Pass `--combined` to build the earlier generated host without the T02 split. Keep the installed folder private.

With the split server running, substitute its local address below.

~~~powershell
python scripts/recorded_walk_browser.py --url http://127.0.0.1:8405/
python scripts/lazy_browser.py --split --url http://127.0.0.1:8405/
python scripts/layer_switch_browser.py --split --url http://127.0.0.1:8405/
python scripts/zero_download.py --measure --generated --split --url http://127.0.0.1:8405/
python scripts/export_browser.py --generated --split --url http://127.0.0.1:8405/
python scripts/switch_browser.py --split --url http://127.0.0.1:8405/
~~~

The checks exercise a fresh gated session, separate model and application accounting, cancellation, failed verification, a stale body-fat response, detail changes and a full assembly loaded in a different order. Switching back to the same visible geometry must reproduce the image within the existing replay tolerance.
