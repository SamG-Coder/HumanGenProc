# M0 skeletal slot crosswalk

[slots.csv](slots.csv) maps the 206 conventional adult inventory slots to **186 distinct evaluated bone meshes** in the original Blender eye-view report. The 185 direct meshes include the mandible. The other 21 slots are named rigid regions of a single Cranium mesh. Those 21 contain all eight cranial slots and thirteen facial slots. The Face collection contains the mandible alone. The 32 tooth meshes are accounted for separately and excluded from the bone count.

## Source lineage

The exact bone name, including side, joins the [preliminary inventory](../../research/reference/PSN511/bones.csv), [later mesh audit](../../research/reference/PSN511/review-3d.csv) and [rig graph](../../research/reference/PSN511-motion/checks/nodes.csv). Keep the original blocked review distinct from the later estimates. The earlier audit lists 15 photograph-constrained and 191 anatomical estimates. Those labels do not establish the accuracy of the later surface.

The rig graph identifies each cranial region through two markers attached to Cranium. These markers do not specify vertex membership or independent movement. Do not transfer the 21 earlier mesh dimensions to the shared surface or count its polygons 21 times. A future per-region surface comparison requires an independently reviewed segmentation.

The nearest joint is obtained by following mesh parents up the rig graph. The 175 distinct nearest joint nodes include four shared groups. Cranium anchors 21 slots and Pelvis anchors both hip bones. Each distal carpal row anchors four carpals plus metacarpals 2 and 3 via Trapezoid and Capitate respectively. Other upstream helpers can also affect these meshes. This count does not measure degrees of freedom.

## Verification

From the repository root, run the offline mapping and regression checks with Python 3.10 or newer.

    python tools/mapping/crosswalk.py
    python -m unittest discover -s tools/mapping

To compare directly with the original report, provide the local file.

    python tools/mapping/crosswalk.py --source PATH/TO/hair-eyes.json

The original source check passed with the [pinned SHA-256](../../docs/rendering.md) at generation. It verified the 2,164-object report and matched all 218 skeletal and dental rig mesh names, expected collections and nonempty geometry. Add --write to regenerate the public CSV only after checking this source. No source mesh or local path is included.

Offline tests cover the public joins and cached mapping. The source check requires the original report. Neither check verifies current Blender deformation, per-vertex correspondence or historical identity. Re-evaluating the live assembly is a separate gate.
