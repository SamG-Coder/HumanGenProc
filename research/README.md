# Research archive

Start with [anatomy](../docs/anatomy.md) and the [measurement register](anatomy.csv). Each source path is relative to the original study output. [The manifest](reference/manifest.csv) lists 23 reviewed CSVs with 8,203 rows. Each file has the original byte hash and the published UTF-8 LF hash. Reproduce the extraction into a fresh directory with `python scripts/collect_reference.py STUDY_OUT NEW_DIRECTORY` if you have the local study. Review all changes before publishing. [The bibliography](reference/sources.csv) indexes 76 distinct links from project notes, including alternatives and rejected candidates. Inclusion records a research lead and does not imply use or a successful download.

## Reading the snapshots

| Directory under reference | What is preserved | Limits |
|---|---|---|
| PSN511 | Preliminary slot inventory and later 3D audit of 206 entries | Different stages. The audit records 15 photograph-constrained estimates and 191 anatomical estimates. Preserve missing evidence. |
| PSN511-motion/checks | Rest node graph, control limits, left and right patella sweeps | Source positions in mm, angles in degrees, control units per row. Head and tail do not specify roll. Limits describe the legacy rig. |
| PSN511-face and PSN511-registration | Edge spacing, mesh diagnostics, gaze samples, margin and contact checks | Stage-specific subsets. Legacy volume units need verification before reuse. A sampled distance cannot rule out collisions. |
| PSN511-voxel | Pair counts, bounds and penetration diagnostics at historical settings | Coordinates in study space. Repeated triangle pairs are possible. Treat candidate crossings separately from confirmed depth. |
| PSN511-skin | Volumes, regional changes, pose and walk checks at fixed settings | Geometric results for a model. A clear skin self-intersection check says nothing about deeper layers. |
| PSN511-assembly-film | Frame statistics and partial coverage checks | 480 frame statistics and 241 privacy records. Require fresh all-frame coverage tests for release. |

All project diagnostics describe offline snapshots. Statistical uncertainty is unknown unless reported. Do not merge these files as observations from one frame or treat numerical precision as measurement accuracy.

## Provenance and rights

- The English archaeological reference is PSN 511 in [Cessford et al.](https://doi.org/10.1080/00665983.2022.2090675) ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)). The study used image measurements and reconstructed surfaces. No individual CT volume is supplied.
- Soft tissue diagnostics come from a filtered, registered, warped and remeshed adaptation of [Z-Anatomy](https://github.com/Z-Anatomy/Models-of-human-anatomy) by Gauthier Kervyn and contributors, derived from [BodyParts3D](https://pmc.ncbi.nlm.nih.gov/articles/PMC2686534/) by Kousaku Okubo and colleagues at DBCLS. The [modern MRI framework](https://emc.nict.go.jp/bio/en-introduce-investigation/high-precision-exposure-assessment.html) is Japanese. Preserve [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) for adapted atlas material. No atlas meshes are included.
- MIT covers original software, documentation and independently authored research tables where applicable. Source works retain their own terms.
- Excluded from the public bundle are participant tables, genomic data, third-party trials, raw papers, images, models and unreviewed inputs. Local source names provide traceability even if a source cannot be redistributed. Verify access and derivative rights before importing any new asset.

## Further project tables

- [Groom inventory](hair.csv) records saved strand settings and counts. See [grooming](../docs/grooming.md) for follicle sources, site proxies and preset assumptions. These are design inputs with unknown biological uncertainty.
- [Life-course register](life-course.csv) distinguishes published population statistics, conversion factors, model assumptions and uncalibrated visual effects. See [the life-history tests](../docs/life-course.md).
