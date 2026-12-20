# Replaying a seed

Enter a whole number from 0 through 999999 and apply it, or open the editor with a fragment such as `#seed=334`. A seed reproduces the starting controls. Manual changes after loading are outside that number. Use `#reference` to open the original assembly.

The [Rust recipe](../crates/life/src/recipe.rs) gives each control a stable key. It mixes the seed with the key bytes using wrapping 32-bit arithmetic and scales the result to a choice index using the high half of a 64-bit product. Adding an independent control leaves existing choices unchanged. Replays depend on the same keys, choice tables and source measurements. The choices describe editor examples and carry no population probabilities.

## What changes

- **Rest pose** opens the [body fat capture](fat-step.md) for the chosen whole percentage from 12 through 32. The original assembly supplies 12%.
- **Walk and gaze** are optional separate captures at 12%. The [walk](muscle-step.md) uses frame 1, 18 or 35. Gaze selects left, right, up, down or convergence. Switching captures requires a fresh assembly. The renderer cannot layer these changes on the seeded fat capture.
- **Hair** uses all 19 [guide banks](hair-step.md). Each choice is either Original or a cap in 0.1 mm increments starting at zero. An omitted cap retains every original tip. Paired brows, upper lashes and lower lashes share a choice within each pair, bounded by the smaller maximum. Each guide retains its own shape up to the cut.
- **Beard** has an independent visibility switch, a 0 to 5 mm trim in 0.5 mm steps and 0 through 7 elapsed days. When enabled, the [regrowth calculation](beard-step.md) stops at each original tip. A disabled beard retains its settings without showing guides.
- **Height** compares the [source span](height-step.md) with the 1758 mm England 2024 male mean by selecting one as the measurement target. This is a proportional preview.
- **Diet** uses [label calculations](diet-step.md) for 1 through 7 days. Daily examples independently select 90, 100 or 110 g protein, 200, 225 or 250 g available carbohydrate and 60, 70 or 80 g fat. These editable examples make no intake recommendation and have no effect on body composition.

## Replay checks

The gram values are daily protein, available carbohydrate and fat, in that order. Trim settings in parentheses are inactive.

| Seed | Rest fat | Beard trim and elapsed time | Height target | Grams per day × days | Walk frame | Gaze |
| --- | --- | --- | --- | --- | --- | --- |
| 0 | 22% | 1.5 mm, 5 days | Source | 100 / 225 / 60 × 2 | 1 | Right |
| 334 | 14% | Off (4 mm, 6 days) | England mean | 110 / 250 / 60 × 1 | 35 | Up |
| 511 | 17% | 0.5 mm, 0 days | England mean | 90 / 200 / 60 × 1 | 18 | Left |
| 999999 | 25% | 4.5 mm, 3 days | Source | 90 / 250 / 70 × 6 | 35 | Right |

Run `cargo test -p human-life recipe` to check these vectors, selected hair lengths, input bounds, paired trims and coverage of Original across all banks.
