# Export from the assembly toolbar

Open **Export** and choose a file. Escape closes the list. Downloads stay local.

- **Viewport image** captures the current protected canvas at its actual pixel dimensions, without the toolbar. PNG is lossless. WebP requests quality 0.95. Use PNG if the browser cannot encode WebP.
- **Editable character** saves the current character settings as formatted JSON. The file contains parameters and needs the corresponding assembly assets to reproduce the character.
- **Layer counts** saves one CSV row for each mesh layer, including hidden layers, then a Hair row with current region, strand and point counts. Zero marks inapplicable columns.
- **Reference rig** downloads a GLB of the reference rig. It excludes the body surface and groom geometry.

A failed export can be retried from the menu. Changing assemblies cancels pending downloads. Remove any unwanted file from the browser's download folder.

Run `node --test tests/export.test.mjs` to check the data formats, same-frame capture contract and encoder failure cases. For a live check, rotate the protected view and compare both decoded images to the canvas, including dimensions and opaque coverage. Change the seed and verify the downloaded recipe reflects the new selection. Compare the CSV sums with the inventory. Switch assemblies during an image encode and verify the old result is discarded.
