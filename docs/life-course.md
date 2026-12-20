# Adult life course and the body editor

This specification covers male characters aged 18 through 65. Each saved scene records the input history, seed, reference body, solver versions, units and evidence status. A user can explore a fictional character over 47 years. Each physiological model has its own shorter evidence window. The editor must identify unsupported intervals before baking. Use the [source register](../research/life-course.csv) to trace each assumption.

## 1. Reproduce the Blender reference

Start with the PSN 511 skin study. Its skeleton is a reconstruction. The inherited comparative atlas uses the Japanese TARO framework. Modern British cohort statistics inform some proportions. Neither the soft tissues nor the skin colour were measured on the historical individual.

In reference mode the body fat slider accepts 12–32 percent with fixed estimated lean mass L = 76.33557472876153 kg (recovered from the 12 percent fixture, rounded to 76.336 in the original notes). For percent p, compute fat F = L × p / (100 − p) in kg and target volume V = L / 1.1 + F / 0.9007 in litres. This two-component approximation omits air spaces. At 12 percent the expected result is 10.409397 kg fat and 80.952984 L. Preserve all 21 integer settings as regression cases and check intermediate interpolation independently.

The original fit used [UK Biobank Table 1](https://www.frontiersin.org/journals/endocrinology/articles/10.3389/fendo.2021.692677/full). For reproduction only, subtract the explicitly estimated head and neck change from the volume increment and split the remainder between arms, legs and trunk in the ratio 2377 to 6278 to 15386. The visceral proxy F × 1703 / 25003 is already included in the trunk budget. These averages describe a sample at one time. They cannot predict the order in which a person gains or loses fat.

For the next fit, track internal and subcutaneous compartments separately. Require registered regional data before allocating internal displacement. Store any unassigned mass and block a calibrated bake if it remains. Preserve eyelid margins, mouth openings and ear recesses with anatomical masks. Solve displacement in rest space, integrate signed volume over the closed envelope and reject inversions. Compare regional thickness against independent slices where available. Total volume alone cannot verify a fold or an orbital fat pad.

## 2. Couple stature to the skeleton

Measure standing height from the support plane to the scalp vertex in a standard pose, excluding hair. Store segment lengths and joint frames in metres. Begin with the reference proportions locked. A uniform scale preview must be labelled geometric. [Segment scaling evidence](https://pubmed.ncbi.nlm.nih.gov/33782957/) motivates independent segment fits. Enable population fitting only after obtaining matched stature, segment lengths and residuals for the target cohort.

Apply a stature edit from the immutable bind pose. Recompute joint centres, muscle attachments, organ supports, skin bindings, follicle roots, collision volumes and inverse bind matrices. Resolve mass and volume against the new frame before retargeting foot contacts. Fat edits leave bone lengths unchanged. A clearance correction must appear in the pose diff with its angle and joint. The isolated Blender study used shoulder adjustments, so compare the requested and resolved motion separately.

## 3. Run a diet history

Use one Rust transaction for sliders, WebMCP and imports. Accept dated intervals with baseline mass, measured or assumed fat fraction, activity and a choice of total energy or macro inputs. For the three-macro mode calculate daily kcal as 4 × protein g + 4 × available carbohydrate g + 9 × fat g. Report omitted energy sources. Reject overlapping dates, nonfinite or negative values, conflicting totals and ambiguous gaps. A 100 g protein, 200 g carbohydrate and 60 g fat fixture yields 1740 kcal. It is an arithmetic test.

Implement the [Hall adult model](https://www.niddk.nih.gov/research-funding/at-niddk/labs-branches/laboratory-biological-modeling/integrative-physiology-section/research/body-weight-planner) only after mapping its published equations, parameter units, baseline conditions, validation populations and time windows to versioned tests. Compare published intake and activity changes at multiple checkpoints. Track model-specific lean, fat and fluid terms exactly once. Never infer a local deposit directly from grams of dietary fat. Disable independent macro effects unless the chosen equations support them.

Persist daily checkpoints and invalidate from the first changed interval. Replaying from a checkpoint must reproduce a full replay. Switching to the fixed-lean slider creates a separate branch with explicit assumptions. When a history leaves the tested range, return the first invalid date, parameter, units, supported range and last valid state. Allow a labelled artist-authored continuation. Keep the original history for undo. No intake recommendations or medical predictions.

## 4. Separate chronological age from exposure

Use independent controls for age, baseline pigment, regional exposure history, coverage and pigment response. Store dimensionless exposure per region and interval. Accumulate covered and exposed time separately. A fully covered region receives zero new exposure in this simplified visual model. Preserve natural pigment when resetting exposure.

- Age changes the baseline material and deformation response. [Manchester measurements](https://research.manchester.ac.uk/files/51278916/Langton_et_al_2017_British_Journal_of_Dermatology_Cutometer.pdf) describe recovery under suction at a specific site. Keep the inherited 0–1 skin resistance dimensionless. Leave failure stress unspecified.
- Give tanning a reversible channel. Use stable surface coordinates and seed for freckles with seasonal contrast. Store persistent pigment spots separately, following the [distinction between ephelides and lentigines](https://dermnetnz.org/topics/brown-spots-and-freckles). Give cumulative photoageing its own roughness and fine relief maps. Response curves remain visual estimates pending longitudinal calibration.
- Keep pulse and flush independent of pigment. Compare under fixed illumination and tone mapping with pulse disabled. Store colour changes in a declared colour space. [Hand colour experiments](https://doi.org/10.1371/journal.pone.0005083) have limited transfer to other regions.

## Acceptance checks

1. Test ages 18 and 65, reject ages outside the interval and reject histories crossing the boundary without partial writes. Check save, undo, replay and automation against the same seeded scene.
2. Reproduce reference formula values within 0.00001 L and require rest mesh volume error below 0.1 percent as proposed engineering tolerances. Check regional sums and visceral accounting. Rebuild 12 → 32 → 12 from the reference and compare vertex positions.
3. Check all 211 reference walk frames at 12, 18, 25 and 32 percent with every anatomical layer loaded and opaque coverage enabled. Record joint drift, foot slip, mesh intersections, inverted faces and missing attachments. Inspect eye closure, ear folds and mouth corners with matched depth and surface views. The earlier isolated surface pass cannot certify the assembled body.
4. At fixed age compare zero and partial exposure. At fixed exposure vary age. Verify stable spot identities during motion, seasonal fading independent of persistent spots and no pigment change from camera moves. Compare native and browser state before measuring renderer differences.
5. Report numerical reproduction, geometric fit, physiological validation and visual review separately. A failed check keeps the last validated scene intact and returns a structured error with the affected region and time.
