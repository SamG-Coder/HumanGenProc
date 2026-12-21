# Exterior composition estimates

The original 12% model and its 13-32% Blender variants are still the only
captured fat shapes. The editor now permits 5-11% using a regional extrapolation
of the 12% model. The number is a visual target. No measured low-fat subject,
medical prediction or body-composition assay is implied. The regional volume
readout is hidden below the capture range and the separate leg-depth study
still describes the archived capture. A plus percentage on muscle gain describes a
target area increase at a limb belly, not kilograms of muscle.

## Calibration

For corresponding vertices of the T09 outer skin, subtract 12% rest positions
from the 14% capture in the renderer frame and divide by two. In each 60 mm
horizontal slice, project this per-point change onto the transverse radial
direction from the section centre. For the limbs use the midpoint between
3rd and 97th percentiles of X and Z. Use the midline as the X origin for
trunk slices. Omit the bounds markers. These are representative results
on the positive X side in millimetres. Y rises upwards, Z points anteriorly.

| Section | Y | X selection | Centre X, Z | Median radial mm per point of body fat |
|---|---:|---|---|---:|
| Calf | 350 | 0-165 | 93, -15 | 0.32 |
| Thigh | 625 | 0-165 | 87, 4 | 0.56 |
| Abdomen | 1075 | 0-165 | 0, 15 | 1.73 |
| Chest | 1300 | 0-165 | 0, -6 | 0.95 |
| Forearm | 1000 | 180-290 | 225, -9 | 0.27 |
| Upper arm | 1300 | 180-290 | 211, -21 | 0.76 |

The GPU field in `body.wgsl` approximates the section slopes with smooth
bands and tapers near joint ends. It shares a continuous rest-frame map across
T02, skin, fibre anchors and the garment before applying recorded movement.
T04 muscle and tendon pages receive only the growth term. The skeleton and
organs stay fixed. A circular section with fixed length would multiply its
radius by sqrt(1 + area gain). This estimate uses that ratio with softer
weights through the trunk and medial thigh, so actual area change varies.
Existing normals are retained. It does not resolve local clearances, remesh
individual muscles or estimate body mass. These controls are saved in the
character settings and affect rendered output, not the original rig export.
