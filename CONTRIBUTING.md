# Contributing

Keep one testable change per commit. Review the staged diff, include the command and result for verification in the pull request, and identify any test that could not run. Keep main usable between milestones.

- New measurements need source, units, population, uncertainty or explicitly missing uncertainty, and permission to redistribute. Separate observations, derived metrics, model parameters and artistic decisions.
- Keep third-party licence notices with assets. Never add private paths, credentials, participant records, raw genome files or unreviewed dumps. Use source links where redistribution is unresolved.
- Every user-facing operation needs a reproducible fixture, a failure case and an undo or recovery path. Changes to seeded generation need replay and migration checks. Keep one validator for interface, automation and file import.
- Check geometry at rest and in motion. Include every enabled layer, record counts, compare against the same seed and camera, and report regressions. A generated illustration cannot establish anatomical correctness.
- Protect every preview, thumbnail, capture and export. Test first load, adapter loss and failed assets with opaque coverage enabled. Do not publish unprotected media.
- For performance claims include hardware, backend, build, resolution, frame distribution, peak memory and matching quality evidence. Record proposed targets separately from measurements.
- Require independent review for new asset rights, privacy-sensitive changes and changes to validation rules. Release only after the milestone acceptance criteria pass.
