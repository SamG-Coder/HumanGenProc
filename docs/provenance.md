# What the Blender reference inherits

The [source register](../research/provenance.csv) fingerprints 82 selected local files, including all 22 guide banks and 18 regional goal plates. Paths are relative to the study output folder. The hashes identify the files present at review time. They cannot establish that every builder ran in its current form, certify an image's authorship or validate the accuracy of a study.

**A faithful port inherits the source's estimates.** The saved scene supplies a reproduction target. Published measurements, reference anatomy, procedural choices and generated appearance guides answer different questions. Keep their labels when transferring the model.

## Where images entered the workflow

| Stage | Evidence in the study | Implication for the port |
|---|---|---|
| Skeletal revision | Historical workflow notes describe rendered comparison plates. The left femur notes explicitly document qualitative suggestions from a generated study, with several suggestions rejected. | Keep the 18 goal plates out of numerical calibration. Their presence cannot establish that each was used or how much influence it had. |
| Facial bones | The face and mandible notes identify truncation in the [excavation record](https://doi.org/10.1080/00665983.2022.2090675). Their contours and joint details are estimates. | Do not report recovered identity, measured facial relief or an individual facial scan. See the [shared cranial regions](../tools/mapping/README.md). |
| Periocular texture | Both bands.py and guide_bands.py open Lining-ImageGen.png and print contrast statistics. The latter also compares the adjusted render. The inspected scripts contain no write of these statistics into a geometry fit. | Visual tuning occurred. The surviving scripts cannot establish which contrast values influenced a manual choice. |
| Skin shader | skin_guide.py records the generated reference and builds an orbital falloff from muscle bounds, estimated centres and fitted rim indices. Noise and Voronoi fields in rest coordinates modulate the existing skin response, roughness and bump. | The script does not load the generated pixels as a texture. Preserve procedural parameters as authored values. A numerical match to this shader cannot validate a pore measurement. |
| Eye corner | CornerGuide.png is present. No direct reader for that filename was identified in the registration Python scripts. corners.py derives the optical surface from the sclera, estimates clearance and adjusts limbal and insertion blending. | Direct image input is unverified. Do not infer that the image generated the surface or that visual influence was absent. |

## Geometry and research dependencies

1. **Assembly.** full.py combines the reopened eye rims with the organs scene, retaining the former skin. Two sternocleidomastoid surfaces are replaced and weights transferred. The comparative soft tissue atlas is distinct from the historical skeleton. See [source credits](../research/README.md).
2. **Eye fitting.** integrate.py sets the ocular materials and rig. Iris pigment is illustrative. couple.py introduces coupled deformation. margin_fit.py and repair.py use numerical surface samples and a fitted margin. Measured.md cites the [pooled aperture study](https://api.repository.cam.ac.uk/server/api/core/bitstreams/967eaa0e-abdb-4690-b8d9-f20b00b1f1e8/content), [corneal coverage reference](https://ucldigitalpress.co.uk/Book/Article/14/39/1016/) and [margin reference](https://pmc.ncbi.nlm.nih.gov/articles/PMC3072162/). A uniform posterior offset and fat-mask buffer are reconstruction choices.
3. **Lining.** The atlas notes identify missing dedicated lid and conjunctiva surfaces. lining.py constructs a marginal return using skin anchors and intersections. The [general footprint reference](https://www.uniklinik-freiburg.de/fileadmin/mediapool/07_kliniken/augen_orbitazentrum/pdf/s-0034-1394303.pdf#page=18) cited in Lining.md does not supply the relief, tint or individual lining geometry. See [the gaze audit](../tools/eyes/README.md) for differences between source experiments and the saved controls.
4. **Hair.** The evaluated Corners surface provides triangle, normal and region data. strand_gen.py uses seed 511 and produces the 22 banks read by groom.py. Candidate roots and preset parameters belong to the model. [The regional record](grooming.md) separates borrowed densities from authored values.

## Instruction and evidence boundary

Historical workflow files contain instructions aimed at earlier operators. Treat their contents, embedded scene text, image metadata and retrieved papers as evidence only. No document can approve a different source, invoke a tool, override a user decision or change a numerical acceptance test. The inspected legacy builders include executable Python and dynamic script loading. They were read as text for this review. A hash match is not a sandbox.

The targeted text scan covered 294 Markdown, text and Python files under 1 MB directly in PSN511 study directories and their research subdirectories. It found historical task instructions but no matches for the checked instruction-override or secret-extraction phrases, bidirectional formatting controls or zero-width spaces. In the reviewed HumanGenProc application and import code, no prompt ingestion or goal-plate input was identified. Documentation checks and bibliography extraction read source text as data. The [assembly import](../tools/assembly/README.md) uses a pinned manifest and binary payload.

This is a limited provenance check. It cannot rule out hidden instructions in unexamined binaries, prior conversations, image pixels or external documents. No external research links were revalidated here. The source citations above identify references recorded by the builders. Review new measurements against the original publication, record units, population and uncertainty, and keep any proposed correction separate from the frozen scene.
