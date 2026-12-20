# M0 Blender reference freeze

[The pin](baseline.json) is a measured summary for one saved Groom scene at frame 240, REST, 12% fat. Two independent BlenderCLI processes produced the same mapping digest. The local source and comparison files were hashed before and after evaluation. The audit never saves a Blender file.

## Reproduce

Run from the repository root. The public check requires Python 3.10 or newer. To run the private check, set BLENDERCLI_EXE to the trusted BlenderCLI binary and STUDY_DIR to a private study directory containing Groom.blend, hair-eyes.json and strand-data/regions.json. Use the recorded build with its bundled Python 3.11 or newer. Output must be a fresh directory. The source model and local diagnostics stay outside version control.

```powershell
python tools/reference/verify.py
& $env:BLENDERCLI_EXE tools/reference/freeze.py $env:STUDY_DIR .local/freeze/run1
if ($LASTEXITCODE) { throw "Blender audit failed" }
python tools/reference/verify.py .local/freeze/run1
```

The last step checks the source hashes, build label, scene state, aggregate metrics and local mapping hash against the pin. A missing file, incomplete evaluation, changed object or digest mismatch blocks acceptance. Investigate differences before replacing a pin. Float bytes can differ across builds or devices. Do not treat a changed digest as a numerical distance.

## Scope and limits

- Anatomy IDs are source object names prefixed with mesh. Groom IDs use hair and region name. IDs survive reorder within this revision. Renames require an explicit migration. The private mapping records layer, material slots, modifier order and a digest of evaluated local coordinates, world matrix, face loops, offsets and material indices. Two additional four-vertex planes, Earth and Haze, are set dressing. They are checked separately and excluded from the 2,164 anatomy meshes.
- All 25 anatomical collections are evaluated against the source object inventory and public layer totals. Hair pools, active strands, points per strand, amount, coarse settings and pigment are checked against the saved report and public controls. Candidate and active curves are fingerprinted with their anchor indices, weights, positions and radii. Only active roots have a live placement test. Their maximum discrepancy is zero at source float precision in this pose. The three hidden beard regions need an explicit M1 activation test.
- Private PGM head views provide nearest vertex depth for front and side, combined and per occupied layer. Each bin is one millimetre. Zero indicates no sample. Only the head window above 1450 mm is retained. Sparse samples can miss surfaces. These checks do not resolve triangle penetration, render-time subdivision, shading, animation or whole-body coverage.
- The previous eye audit flagged 3,931 medial rectus contact pairs. Eyelid bridges, ear fold loss and the historical muscle crossings in [the archive](../../research/README.md) remain review cases. The legacy rig table and the aggregated cranium and face need independent slot mapping. This freeze provides a reproducible Blender comparison point. It does not certify historical accuracy, validate anatomical completeness or establish Rust parity.
