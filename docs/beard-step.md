# Beard trim and recovery

The original [Blender groom](../tools/groom/README.md) has three dormant beard banks. Its saved amount is zero. Explicit activation selects every candidate using the original coarse thresholds, unit length and unit diameter. Each guide keeps all seven control points, its anchor triangle, barycentric weights, local offsets and radius profile. The Rust evaluator rebuilds positions on the selected skin before any trim. Apply a fresh activation to the original assembly after each pose change.

These measurements use the six segment lengths along each original local guide, with the Blender maturity adjustment. The last two columns are model outputs, averaged over the full activated bank. Shorter fibres remain shorter than the requested cut.

| Bank | Guides | Coarse threshold | Mean mm | Maximum mm | Mean after 3 mm trim | Mean one day later |
|---|---:|---:|---:|---:|---:|---:|
| Cheeks | 3,067 | 70% | 2.749 | 7.649 | 2.206 | 2.385 |
| Jaw and chin | 2,636 | 86% | 3.739 | 7.965 | 2.597 | 2.863 |
| Upper lip | 280 | 80% | 3.420 | 7.020 | 2.509 | 2.745 |

The [ATSDR panel discussion, section 2.4](https://www.atsdr.cdc.gov/hac/hair_analysis/2.4.html) reports a mean of 0.38 mm per day for beard hair. This sits within the 0.3 to 0.5 mm per day range in [The male beard hair and facial skin](https://doi.org/10.1111/ics.12328). The preview applies one adult average across these regions. Neither source supplies individual, medieval English or region-specific growth rates. The bank densities and coarse thresholds are Blender presets.

For each guide use the smaller of its original length and the trim length plus 0.38 mm per elapsed day. Always start from the uncut guide. The maximum is a constraint of the imported geometry. This rule applies to Original stubble.

## Styled beards

[Research from Reading](https://onlinelibrary.wiley.com/doi/full/10.1111/ics.12330) describes differences in coverage, density and direction among individuals. The [beard biology review](https://doi.org/10.1111/ics.12328) discusses regional density and shaft orientation. [Bradford follicle research](https://pubmed.ncbi.nlm.nih.gov/1517703/) supports treating androgen-sensitive beard growth separately from scalp growth. These papers provide no individual follicle map for PSN 511. No age, hormone or ancestry prediction is made.

The editor separates coverage (continuous, low cheek line, sparse cheeks, disconnected or patchy), shaft texture (natural, straight, wavy or curly), trim style and regional density. These are design controls. The five examples represent overlapping variations rather than a clinical classification. The original stubble preset bypasses them.

For longer styles, sample the active T09 mesh by triangle area and store the vertex indices and barycentric weights used by the walking renderer. Include the downward facing surface under the chin. In the reference frame the chin projects about 118 mm forward at 1510 mm elevation, dropping to 75 mm at 1490 mm. The mouth is around 1532-1544 mm and the upper lip bank spans 1546-1555 mm. The coverage function uses softened boundaries around those landmarks. It uses a higher sampling density on the upper lip. Exact boundaries, density, curvature, correlated length variation and taper are procedural estimates. A change of body composition resamples the current surface and may change individual follicles.

The trim plus elapsed growth sets a maximum of 65 mm, or 24 mm for moustache strands. The visible length depends on region, style, variation and curl. Curly strands have 21 points and other extended styles have 13. No follicle cycle or individual growth rate has been inferred. A zero-length cut and disabling visibility are separate actions.

## Local reproduction

Run the [original groom sample](../tools/groom/README.md) first. The exporter reads the pinned guide pack as data and copies the three records without changing their bytes. The private output stays under .local/beard. The loader checks the complete 861,576 byte pack before decoding. A corrupt pack or already activated assembly is rejected before changing any banks.

~~~powershell
python tools/beard_pack/export.py
cargo test --release -p human-assembly -p human-life beard -- --include-ignored
~~~

The local attachment test checks the 5,983 barycentric roots within 0.001 mm per axis and the three rest mean arc lengths within 0.0001 mm. These checks cover the underlying guide geometry. Screen appearance, occlusion and styling still require renderer tests.
