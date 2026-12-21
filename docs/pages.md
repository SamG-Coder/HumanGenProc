# Public browser alpha

[Open Studio](https://samg-coder.github.io/HumanGenProc/) in a current WebGPU browser with hardware acceleration enabled. The page uses project-relative paths. A visitor needs no Blender installation, local model server, Rust toolchain or login.

## Using the editor

- **Design** edits a character in place. Try [seed 838865](https://samg-coder.github.io/HumanGenProc/#seed=838865) or [English 05](https://samg-coder.github.io/HumanGenProc/#english-1300s=05). Preset portraits come from the ten public WebGPU head views.
- **Rig** opens the jaw, moves it forward or glides it sideways. Use **Close-up** to centre the mouth. **Reset** closes it. Returning to Design resets the jaw. Loading teeth on first opening leaves the selected layer mask intact.
- **Layers** exposes 23 layers. The default Exterior draws skin, hair, eye surfaces and the fitted garment. The [all-layers link](https://samg-coder.github.io/HumanGenProc/#assembly) loads the larger anatomy set immediately.
- **Export** saves a PNG, WebP, design recipe, source-layer CSV or 532-joint rest GLB. The rig download represents the original rest skeleton. The separate [HGR1 bindings](rest-rig.md) require the original base topology. The character mesh, slider edits and animation clips are absent from the GLB.

Public code and adapted anatomy have separate terms. See [credits and component review](alpha-provenance.md) and the [distributed notices](https://samg-coder.github.io/HumanGenProc/NOTICES.txt). The recorded walk stays in the private local edition. Heart and vessel, neural and visceral geometry is withheld. The optical stream has its own check. Presets are illustrative, and the oral lining and soft-tissue motion are estimates. This is a character editor for visual exploration.

## Run the public package locally

Download `HumanGenProc-web-alpha.zip` from the [prerelease](https://github.com/SamG-Coder/HumanGenProc/releases/tag/v0.1.0-alpha.1). From a matching checkout, stage the package into an empty project path and start a static server. The verifier needs Python 3.11 or later. Use a new destination for each extraction.

~~~powershell
python scripts/verify_pages.py stage release/alpha.json .local/site/HumanGenProc --archive .local/HumanGenProc-web-alpha.zip
python -m http.server 8455 --bind 127.0.0.1 --directory .local/site
~~~

Open `http://127.0.0.1:8455/HumanGenProc/`. Use an HTTP server because browsers restrict file URLs for WebAssembly and model requests.

## Building a candidate

Maintainers use the registered split Studio as a private source. The [static builder](../scripts/build_pages.py) reads the reviewed bake pages, split skin and fat streams, isolated eyes, registered skin patches and rest rig. It never copies a private installation. Its code path has no dependency on the clip file, server executable or combined model archive. Generated hands, feet and thorax share the browser's Rust implementation. The separate surface refinements retain the original registered skin and attachments.

1. Reproduce the [rest exports](rest-rig.md). Use BlenderCLI to export the independent T09 rest group. Pack the registered lip, hand and foot patches in that order with [the detail packer](../tools/assembly/pack_detail.py). The public builder validates both hashes.
2. Use the locked Rust toolchain and dependencies, the WebAssembly target, wasm-bindgen CLI 0.2.130 and the Rust documentation component. Keep new assets under the ignored local directory.
3. For the first build use `--preview` in place of `--portraits`. Serve it locally. Save the ten preset head views as full-resolution PNGs in order. Run [character_previews.py](../scripts/character_previews.py) on these ten captures. The release build must include the reviewed portrait strip.

~~~powershell
& $env:BLENDERCLI_EXE tools/rig/skin_rest.py $env:GROOM .local/rig-rest/mandible.bin
python scripts/build_pages.py .local/candidate/HumanGenProc --from-studio .local/hybrid --rig .local/rig-rest --detail .local/registered-final.bin --portraits .local/public-portraits/portraits.webp
python scripts/verify_pages.py check .local/candidate/HumanGenProc
python -m http.server 8456 --bind 127.0.0.1 --directory .local/candidate
~~~

Run browser checks in a second terminal with Playwright, Pillow and Microsoft Edge available. These tests use the normal GPU configuration.

~~~powershell
python scripts/alpha_browser.py http://127.0.0.1:8456/HumanGenProc/ .local/review --exhaustive
~~~

The exhaustive pass exercises both detail levels, all 23 individual layer toggles, 5–32% composition controls, presets, rest downloads, grooming, jaw movement and the full-assembly deep link. It rejects unexpected requests and browser errors. Check the resulting frames against the matching private Studio. Keep private observations and screenshots off the public site.

## Release and rollback

Commit and push the reviewed source before packaging. The package command requires a clean checkout. Use the next unused alpha tag when updating the site.

~~~powershell
python scripts/verify_pages.py package .local/candidate/HumanGenProc .local/release-1 v0.1.0-alpha.1
~~~

The command produces the ZIP, a release record and a freshly extracted verified site. Its exact allowlist covers 90 files. The verifier checks every model input against a fixed hash, checks the 532-joint GLB and validates all 9,910,077 rest influences. The release record pins the archive byte count and SHA-256. Keep assets in the GitHub prerelease and commit only the reviewed record as `release/alpha.json`. The manual **Publish checked alpha** workflow on main obtains the specified release, checks the full archive before extracting anything, uploads only the verified directory and deploys via GitHub Pages. It requires neither the private installation nor a machine-specific secret.

To roll back, restore the previously reviewed release pin and its matching verifier on main, run the same workflow and repeat the live checks. Do not overwrite old release assets.
