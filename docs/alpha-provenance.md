# Static browser alpha provenance

**Public alpha record, 21 December 2026.** The alpha serves static character design and the rest rig. The regular local Studio has additional features and private material. Never copy a complete local installation to Pages. A file sent to a browser can be saved by its recipient.

## Model credit

The browser notice generator copies the following credit verbatim. Keep it with the static adaptation, its licence links and the software notices. The original software has its own [MIT licence](../LICENSE).

~~~text
HumanGenProc static model

The adapted anatomical model is shared under Creative Commons Attribution-ShareAlike 4.0 International.
https://creativecommons.org/licenses/by-sa/4.0/
This includes the adapted anatomy, model-specific data, rest binding tables
and preset renders. The original software is available under the MIT licence.
Download the adapted model from the web alpha package on the releases page.
https://github.com/SamG-Coder/HumanGenProc/releases
Source code and build instructions
https://github.com/SamG-Coder/HumanGenProc

BodyParts3D, © The Database Center for Life Science licensed under CC Attribution 4.0 International
https://dbarchive.biosciencedbc.jp/en/bodyparts3d/lic.html
https://creativecommons.org/licenses/by/4.0/
Z-Anatomy - The libre 3D atlas of anatomy - CC-BY-SA 4.0
Human models and anatomy by Kousaku Okubo, Gauthier Kervyn and contributors.
Additional atlas reference credit for cranial nerves and foramina
University of Dundee, Centre for Anatomy and Human Identification (CC BY 4.0).
https://github.com/Z-Anatomy/Models-of-human-anatomy/tree/bb293be456f6d2245191f37752d14ec76894740d

HumanGenProc contributors filtered and triangulated the comparative atlas,
registered and warped it to the reconstructed skeleton, remeshed the skin,
fitted tissues and eyes, added surface detail, material fields, groom
attachments and body composition controls, and encoded the results for WebGPU.
The soft-tissue framework is based on modern comparative anatomy, including
the Japanese TARO reference. It does not measure a medieval person's soft tissues.

Archaeological reference © 2022 Craig Cessford and Benjamin Neil,
The people of the Cambridge Austin friars, Archaeological Journal 179(2).
https://doi.org/10.1080/00665983.2022.2090675
https://creativecommons.org/licenses/by/4.0/
The reconstruction uses scaled traces and measurements from published images
of PSN 511, including Figure 13 and supplementary Figure S39. Missing forms,
articulation and individual appearance are estimates. The presets are
illustrative designs. No personal genome, scan or source photograph is supplied.

Preserve attribution, indicate changes and share adaptations of the anatomical
model under CC BY-SA 4.0. The original authors do not endorse this product.
The study and its estimates are for visual exploration.
~~~

## Evidence for the selection

- The SHA-256 of the study's atlas archive was `e029688545627bd0214b269e1063143abb580aad72b2c2445d6d8a9a0d9da736`. Its Git blob `f43cabc6f366b2a6058dd2ed4a2b3c7b9b2492cb` matches the [7 June 2024 revision](https://github.com/Z-Anatomy/Models-of-human-anatomy/commit/bb293be456f6d2245191f37752d14ec76894740d). The [licence bundled at that revision](https://github.com/Z-Anatomy/Models-of-human-anatomy/blob/bb293be456f6d2245191f37752d14ec76894740d/License.txt) specifies CC BY-SA 4.0. The [current licence pointer](https://github.com/Z-Anatomy/Models-of-human-anatomy/blob/master/License.txt) links to [Z-LICENSE](https://docs.google.com/document/d/1peWW_7IiVgTTAwcI_auv38YSJ6qGWRuTMxzzhkRpXIk/edit?tab=t.0), which distinguishes material shared before 2027 and asks for the modified model and application code to be shared. Recheck any replacement atlas against its own terms.
- The older atlas credit for BodyParts3D referred to CC BY-SA 2.1 Japan. The [database's licence notice](https://dbarchive.biosciencedbc.jp/update_histories/180) explains the change to [CC BY 4.0](https://dbarchive.biosciencedbc.jp/en/bodyparts3d/lic.html). BodyParts3D and the Z-Anatomy adaptation carry different terms. The [BodyParts3D paper](https://pmc.ncbi.nlm.nih.gov/articles/PMC2686534/) and [NICT description](https://emc.nict.go.jp/bio/en-introduce-investigation/high-precision-exposure-assessment.html) document the comparative source.
- The [archaeological publication](https://doi.org/10.1080/00665983.2022.2090675) reports PSN 511. The [research register](../research/README.md) distinguishes 15 photograph-constrained estimates from 191 anatomical estimates. The study's fitted geometry and [appearance guides](provenance.md) cannot establish the subject's individual facial features.
- The [upstream credits](https://github.com/Z-Anatomy/Models-of-human-anatomy/blob/bb293be456f6d2245191f37752d14ec76894740d/Readme.md#attributions) list University of Washington brain and white matter references, University of Dundee CAHID cranial nerves and foramina under CC BY 4.0, Dundee School of Medicine inner ear under CC BY-NC-SA 4.0 and Lissie Cowley's kidney under CC BY-NC 4.0. The upstream text does not identify the provenance of each resulting triangle. Keep neural and visceral pages out pending a component-level review. The optical subset is isolated by material and verified separately. No atlas software, dictionary definitions or source images are bundled with the static geometry.

The [atlas author’s clarification](https://github.com/Z-Anatomy/Models-of-human-anatomy/issues/10#issuecomment-7768303694) asks for open access to application code. The source of the reader and build tools is public. The adapted model and model-specific resources are supplied separately under CC BY-SA 4.0. The MIT licence covers original independent software. The package includes links to the [source](https://github.com/SamG-Coder/HumanGenProc) and [downloadable adaptation](https://github.com/SamG-Coder/HumanGenProc/releases). Four intrarenal vessel curves in T05 are separate from T08 kidney meshes, but [their provenance remains unresolved](https://github.com/Z-Anatomy/Models-of-human-anatomy/issues/12#issuecomment-6321920371). Withhold all T05, T07 and T08 geometry.

## Reviewed local inventory

The following names are relative to a local split Studio installation. This table describes source inputs and exclusions, not a directory to upload. Build the public host separately, use an explicit file allowlist, and check both the staged files and browser requests against it. Keep the [share-alike conditions](https://creativecommons.org/licenses/by-sa/4.0/legalcode.en#s3) alongside any published adaptation. The local installation notice and model archive remain private.

| Local path | Content and release treatment |
| --- | --- |
| `apps/web/index.html`, `assembly.css`, `export.css`, `assembly.js` | Rebuild from reviewed source for the static host. Remove private-only UI and preloads. |
| `apps/web/pkg/human_host.js`, `apps/web/pkg/human_host_bg.wasm` | Generate from the public feature set. Exclude original local bindings and binaries. Include the runtime notices. |
| `apps/web/portraits.webp` | Exclude the private strip, screenshots, snapshots, photographs, video and reference overlays. Generate the public preset portraits afresh as head-only views with the approved static build. Apply the model credit to the generated portraits. |
| `bake/exterior.bin`, `bake/exterior-13.bin` through `exterior-32.bin` | T09 skin, T11 lining, groom inputs and static composition deltas. The [split format](../crates/assembly/src/editable/split.rs) includes inventory names and counts for the broader model. These do not contain the corresponding internal mesh arrays. |
| `bake/adipose.bin`, `bake/adipose-13.bin` through `adipose-32.bin` | Optional T02 surface and static composition deltas. Exterior body shape controls can use the exterior files independently. |
| `bake/eyes.bin` | Independently verified 71,718-byte optical stream. The [baker](../apps/studio-bake/src/eyes.rs) retains only optical classes 2, 3, 4 and 6 from the neural layer. No whole neural page is needed for these eyes. |
| `bake/detail.bin` | The registered patches and rest weights are pinned independently. The public builder reads the evaluated T09 Mandible membership directly from the frozen assembly export. The [packer](../tools/assembly/pack_detail.py) can combine replacement surfaces, anchors and tissue classes. Limit inputs to the approved skin, nail, lip and mouth reconstructions. Exclude raw donors, snapshots and development files. |
| `bake/full.json`, `bake/viewport.json` | Static manifests. Their 2,164 material frames are per-mesh shading coordinates. Entries for omitted pages remain metadata, so disabled layers must also be blocked in the runtime. |
| Full pages 000 to 004, 008 to 029, 031, 036 to 038 | Static skeleton and tissue geometry. The renderer generates the hands, feet and thorax. No fallbacks for these generated layers ship. |
| Viewport pages 016 to 018 | Lower-detail muscles. All other eligible viewport pages reference full-detail assets and resolve to the same browser cache key. |
| Full pages 030, 032–035 and viewport pages 019, 021–023 | Exclude T05 heart and vessels, T07 neural and sensory and T08 visceral pages, including shared references. Recompute indices from layers 15, 17 and 18 if the manifest changes. |
| `bake/walk.bin`, `bake/legs*.bin`, `bake/fit-legs*.bin` | Exclude the motion capture and all 170 diagnostic projections. Omit motion clips, playback commands and animation preloads. |
| `model.hgp`, `bake/edit.bin`, `human-studio-server.exe`, `README.txt` | Exclude the private local archive, redundant combined stream, native server and installation notes. No Blender files, genomic records, participant records or unpublished research inputs belong in the website. |
| `LICENSE`, `THIRD_PARTY_NOTICES.txt` | Retain the original project and NumPy notices alongside the model credit and dependency licences. |

The public build stages the selected static files at `assets/bake/`. Both rest downloads have their own SHA-256 and content checks. The original [reference rig](rig-export.md) has 486 archived axes. The newer HGR1 extractor reads 532 rest bones, helper and parent transforms, binding references and weights. The 532-joint GLB includes weighted line guides. HGR1 includes the full independently generated rest binding tables, including object IDs for private layers. These are weights and transforms only, with no positions from those meshes. Neither the source Blender scene nor animation clips belong in these downloads.

## Release checks

1. Build from an identified commit and lockfile. Generate the notices using `python scripts/alpha_licenses.py NEW_FILE` on the same toolchain with the Rust documentation component installed. Link the notices and matching public source from the site.
2. Record the hash of each approved static input. Validate the detail sources, layer assignments, shared references and motion exclusion on every new bake. A source-only CI check cannot verify privately generated inputs.
3. Test a cold load, composition changes, both detail levels, all exposed layer controls and the rest rig export on the public build. Verify unavailable file requests and fallback routes cannot return excluded bytes. Keep distribution decisions and anatomical accuracy as separate checks.
