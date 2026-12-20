# Diet step 1 - food energy over time

The [Rust ledger](../crates/life/src/diet.rs) records intake in kcal. It accepts either the declared daily energy or a daily amount of three macronutrients. Choose one mode per interval to avoid counting food twice.

## Input convention

For nutrition labels, [Annex XIV](https://www.legislation.gov.uk/eur/2011/1169/annex/XIV/data.xht?wrap=true) and [Public Health England, page 13](https://www.gov.uk/government/uploads/system/uploads/attachment_data/file/685359/Calorie_reduction_The_scope_and_ambition_for_action.pdf#page=13) give the conversion factors. The grams must be the amounts consumed each day, adjusted for servings.

| Component | kcal per gram |
|---|---:|
| Protein | 4 |
| Carbohydrate by weight, excluding polyols and fibre | 4 |
| Ordinary dietary fat | 9 |

The UK [food composition documentation](https://assets.publishing.service.gov.uk/government/uploads/system/uploads/attachment_data/file/971021/McCance_and_Widdowsons_Composition_of_Foods_integrated_dataset_2021.pdf#page=16) distinguishes label weight from carbohydrate expressed in monosaccharide equivalents. The latter uses 3.75 kcal per gram and requires a different input convention. Macro mode omits alcohol, fibre, polyols, organic acids and special fat substitutes. Use the declared energy mode when those contributions matter.

The [project fixture](life-course.md) uses 100 g protein, 200 g carbohydrate and 60 g fat. This yields 1,740 kcal per day and 12,180 kcal across seven days. The values test arithmetic and carry no intake recommendation.

## Replay and scope

Day zero is the first day of the character's history. A seven-day interval beginning at zero covers offsets 0 through 6. Append the next interval at 7. Ledger copies capture the running total and next day. A caller can replay the same intervals from a saved copy. Gaps, overlaps, empty durations, invalid numbers and overflow leave the previous state intact. The ledger retains no calendar dates or persistent history. Callers must retain the original entries.

The original PSN511-registration/NOTICE.md and PSN511-skin/README.md describe a fixed-lean body with an explicit fat control. A food intake alone cannot determine energy expenditure or changes in mass. The [fat branch](feature-map.md) remains independent. The male character uses the same food energy factors as every other adult. Physiological changes require separate baseline, activity and time-course validation as specified in the [life-course plan](life-course.md).
