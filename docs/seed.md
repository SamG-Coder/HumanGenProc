# Replaying a seed

Enter a whole number from 0 through 999999 and apply it, or open the editor with a fragment such as `#seed=334`. A seed reproduces the starting controls. Manual changes after loading are outside that number. Use `#reference` to open the original character in Exterior, or #assembly for the complete scene.

The [Rust recipe](../crates/life/src/recipe.rs) gives each control a stable key. It mixes the seed with the key bytes using wrapping 32-bit arithmetic and scales the result to a choice index using the high half of a 64-bit product. Adding an independent control leaves existing choices unchanged. Replays depend on the same keys, choice tables and source measurements. The choices describe editor examples and carry no population probabilities.

## What changes

- **Rest pose** opens the [body fat capture](fat-step.md) for the chosen whole percentage from 12 through 32. The original assembly supplies 12%.
- **Hair** uses all 19 [guide banks](hair-step.md). Each choice is either Original or a cap in 0.1 mm increments starting at zero. An omitted cap retains every original tip. Paired brows, upper lashes and lower lashes share a choice within each pair, bounded by the smaller maximum. Brow styles can comb the trimmed guides.
- **Beard** selects visibility, style, trim in half millimetres and up to seven days since trimming. Original stubble uses the [captured tips](beard-step.md). Longer styles procedurally extend strands at the existing roots.
- **Height** sums two independent integer draws from 0 to 115 mm above 1625 mm. See [segment lengths](height-step.md). The original reference height and England male mean remain available in the inspector.
- **Diet** uses [label calculations](diet-step.md) for 1 through 7 days. Daily examples independently select 90, 100 or 110 g protein, 200, 225 or 250 g available carbohydrate and 60, 70 or 80 g fat. These editable examples make no intake recommendation and have no effect on body composition.

The [identity controls](../crates/host/src/identity.rs) use independent integer channels for face width, jaw width, chin length, cheeks, nose width and projection, brow height, eye spacing, skin brightness, warmth and freckles. They also select eye pigment, a scalp cut, hair colour, fabric and dye. The original skin landmarks guide these variations. The settings are artistic choices. Character JSON includes the displayed settings under controls.appearance. Motion has a separate clock and does not change the saved character.

## Replay checks

Walk and gaze are archived recipe values only. They have no effect on the browser design and stay out of its JSON export. The gram values are daily protein, available carbohydrate and fat, in that order. Trim settings in parentheses are inactive.

| Seed | Rest fat | Beard trim and elapsed time | Height target | Grams per day × days | Walk frame | Gaze |
| --- | --- | --- | --- | --- | --- | --- |
| 0 | 22% | 1.5 mm, 5 days | 173.0 cm | 100 / 225 / 60 × 2 | 1 | Right |
| 334 | 14% | Off (4 mm, 6 days) | 168.7 cm | 110 / 250 / 60 × 1 | 35 | Up |
| 511 | 17% | 37 mm, 0 days | 179.7 cm | 90 / 200 / 60 × 1 | 18 | Left |
| 999999 | 25% | 26.5 mm, 3 days | 176.7 cm | 90 / 250 / 70 × 6 | 35 | Right |

Run `cargo test -p human-life recipe` to check these vectors, selected hair lengths, input bounds, paired trims and coverage of Original across all banks.

## White English / 1300s

Choose a study in the Character panel or open #english-1300s=01 through #english-1300s=10. The [ten studies](../crates/host/src/english.rs) each start from a seed and apply editable settings. Applying the numeric seed alone restores its original recipe. Use the numbered link for the study and export the character JSON to record subsequent edits.

The visual brief for each generated sheet starts with "White English adult male living in England in the 1300s (1300-1399)." These are fictional portraits. Their slider values describe the requested designs and carry no population or archaeological estimates.

The first four entries of controls.appearance.detail adjust eye line, lower face length, jaw angle width and chin height from -100 to 100. The remaining four adjust lip colour, cheek flush, crease contrast and forehead lines from 0 to 100. Geometry follows the common rest-space deformation. Pigment stays registered to the original surface. The independent scalpProfile selects original, fuller sides, receding crown, ear-length waves, loose curls, hand-cut crop or long part in order from 0 to 6. A bare scalp remains bare.

The contours array controls orbital scale, nose tip width, lip height and jaw taper. Each value ranges from -100 to 100. The additional contours and detail channels use their own deterministic seed streams. Existing numeric seeds now include those variations. Opening the original model leaves them neutral.

## Portrait refinement

The character JSON stores sixteen additional values under controls.appearance.sculpt. These use independent deterministic seed channels 80 through 95. The first twelve controls run from -100 to 100. The final four run from 0 to 100.

| Positions | Controls in order |
| --- | --- |
| 0 to 3 | Upper lid, lower lid, lid hood, eye opening |
| 4 to 6 | Bridge curve, nostril flare, tip rotation |
| 7 to 9 | Philtrum, Cupid's bow, corner depth |
| 10 to 11 | Forehead arc, temple depth |
| 12 to 15 | Visible ageing, pore detail, pigment variation, under-eye shade |

Face reset and New face preserve the four skin settings. Skin reset clears them. Choose Original model for the neutral surface and original grooming. New seeds use these channels, so an older build may show a different portrait for a given numeric seed.

Visible ageing combines cheek and lower-face displacement with shading around the eyes, mouth and nose. Its value is an artistic intensity, independent of chronological age. Pore detail changes the surface colour at close range. The nose and eyelid controls deform the existing surface and attached layers together. They do not create new openings or independent eyelid rigs.
