# Grooming, growth and the AI barber

This port specification uses a [22-region fixture](../research/hair.csv) of aggregate controls and counts from the Blender prototype (strand_gen.py, groom.py and its regions report). It contains no root positions or mesh samples. Scalp hair needs a new implementation. The fixture describes a designed appearance and cannot establish a historical individual's hair.

## What the numbers mean

* The reference run holds 281,986 candidates and selects 204,380 before display culling. Amount selects ranks within each pool. Coarse selects terminal-style fibres by a separate spatially correlated maturity score. Neither percentage guarantees an exact observed fraction.
* Body sampling uses a Poisson mean of clamped mask weight × triangle area in mm² × rate per cm² / pool_norm_pct. This combines conversion to cm² with compensation for thinning at the nominal amount. Beard pools use 65 as denominator yet start at zero visibility. Fixed brow and lash pools leave both rate columns empty.
* Site names in rate_basis trace to [Table 1, follicle density by site](https://pmc.ncbi.nlm.nih.gov/articles/PMC9476987/). These are all follicles per cm². Back density applies to both back regions. Proxy means another site's value was borrowed. Preset means an artistic rate without site evidence. Masks, nominal lengths and diameters, coarse thresholds, point counts and shader settings are prototype choices. Length is an input scale before curvature and variation. Melanin is a shader scalar.
* Each eye starts with 125 upper and 78 lower lashes. Check against [the eyelash review](https://pmc.ncbi.nlm.nih.gov/articles/PMC9870835/) reporting 90–160 upper across 5–6 rows and 75–80 lower across 3–4 rows. Verify rows separately from counts. Anchor on moving lid margins. Use [brow restoration](https://pmc.ncbi.nlm.nih.gov/articles/PMC10264316/) as a directional reference for converging flow. Surgical graft counts cannot validate strand counts.

## Growth over time

Keep biological age (18–65), elapsed days since grooming and regional overrides independent. Track phase, retained length, natural pigment and treatment history. Advance growing fibres, hold resting fibres and reset shed fibres on replacement. Cache dated checkpoints for backwards scrubbing. Growth after a cut adds untreated length at the root. Re-evaluate maturity and greying on new growth with stable individual thresholds.

[Seago and Ebling](https://pubmed.ncbi.nlm.nih.gov/4015973/) studied upper arm and thigh cycles in young adults. [Panhard et al.](https://pubmed.ncbi.nlm.nih.gov/22716034/) found substantial variation in greying worldwide. Neither supplies English male beard, scalp and body curves from 18 to 65. Store per-region age knots with cohort, unit, sample size and uncertainty. Leave unsupported channels constant by default and label authored curves as estimates.

## Editor and WebMCP proposal

Share one Rust command path between sliders and tools. Use anatomical left and right. Body off affects torso and limbs while preserving scalp, beard, brows and lashes. Keep visibility independent from shaving. Add scalp crown, fringe, temples, sides and nape plus a sideburn transition before offering fades.

1. Inspect returns revision, supported zones, ranges, coverage, age source and locked regions. Select by zone and optionally geodesic distance to a landmark. Prevent selection crossing lips, ears or lids.
2. Preview a transaction. For example, trim jaw and chin to 3 mm, blend over 6 mm and dye the distal half chestnut. Trim caps arc length without extending short hairs. Blend by surface distance. Distinguish cut and tapered tips. Comb changes tangent direction while preserving length and root. Dye records linear colour, coverage and intervals along each fibre.
3. Return affected roots, length quantiles before and after, clipping counts, changed zones, estimate warnings and a preview token bound to revision and operations. Commit only that preview once. Reject stale edits, nonfinite input, unsupported regions and invalid ranges atomically with a field path, allowed values and recovery hint. Undo restores all channels including treatment history.

## Rendering and acceptance

* Preserve triangle vertex IDs, barycentric weights and guides in a local orthonormal frame. Rebind explicitly on topology change. Replay frozen fixtures from sequential seed 511. For new assets derive independent streams per seed, region, root and property. Record sampler version. Compare native and WASM guide buffers before GPU expansion.
* Expose length and diameter scales (legacy ranges 0.1–2 and 0.2–2), curl, clumping, flyaways, taper, pigment, grey fraction, redness, dye and roughness. Start longitudinal and radial roughness at 0.37 and 0.48. Use tangent-dependent highlights, transmitted light and filtered coverage. Check untreated roots, dyed ends and shaved stubble in grazing light.
* Update dirty regions only and expand visible guides on GPU. Keep nested rank subsets across detail levels with coverage compensation. Preserve lashes in close-ups. Record frame time percentiles, bytes uploaded, resident memory and visible strand count per device for close-up, full body and rapid slider edits.
* Gate parity on exact counts for the frozen asset, monotonic density, unchanged neighbours after edits, reversible body off and identical replay after undo. Test blinks, extreme gaze, smiles, walking and changing body composition with all layers present. Reject detached roots, corneal intersections and strands leaking across masked boundaries. Test scalp seams, trim idempotence, dye regrowth, stale previews and unsupported age extrapolation.
