# Body fat step 1

The [Rust selector](../crates/life/src/fat.rs) accepts integer model settings from 12% to 32%. The original 12% assembly has an empty state key. Each higher value selects an independently evaluated Blender capture at frame 240 in REST. Return to the original assembly before applying any selection. Unsupported values fail, including fractional inputs. There is no interpolation or pose mixing.

## Two separate measurements

The [Blender ledger](../tools/fat/baseline.json) records the largest vertex shift on each of four surfaces relative to 12%. A maximum is a displacement, not a layer thickness. At 32% the skin shifts by up to 64.168 mm and the subcutaneous envelope by 64.165 mm. The two eye margin surfaces also move by up to 2.017 and 1.994 mm. Keep that effect under review. All 204,380 active strands move at this setting. This counts a strand once if any of its points moved.

The [earlier skin study](../research/reference/PSN511-skin/distribution.csv) records modelled volume gains. The Rust fields ending in _gain_l reproduce those historical values relative to 12%. They describe an earlier reconstruction. They are unsuitable for reporting the volume of the current assembly. At 18% the historical trunk gain was 4.447 L and at 32% it was 17.887 L.

The original [distribution model](life-course.md) used regional means from [UK Biobank pilot imaging, Table 1](https://www.frontiersin.org/journals/endocrinology/articles/10.3389/fendo.2021.692677/full). The study describes a cohort at measurement time. The fixed lean mass, use of regional averages as growth proportions and head and neck estimates are modelling decisions. Individual changes with diet or training remain unresolved.

## Verification

Run the [private payload checks](../tools/fat/README.md) with the original assembly. The Rust tests compare all 20 capture hashes with the renderer state pins, all displacement and strand summaries with the Blender ledger, and all 21 regional volume rows with the earlier study. UI summaries round distances to micrometres and volumes to microlitres. Preserve the original files for numerical review.
