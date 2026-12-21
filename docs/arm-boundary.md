# Arm separation during body edits

The previous stature field identified an arm by lateral distance with a
25 mm blend. Thumb vertices could receive a mixture of hand and pelvic
translation. The composition field started the same blend at 153 mm near
the waist. At 32% body fat the lateral hip reaches 195 mm even though the
medial hand starts near 200 mm at the same height.

The editor reuses [the walk boundary](../crates/body-render/src/motion.wgsl)
in bind space. It includes depth at the hand and forearm. The first
arm-weighted skin vertex is 645.34 mm above the study origin, so the arm
term is zero below 640 mm. From 1110 to 1205 mm the shader blends back to
the shoulder fields. Both passes keep garment panels on the pelvic field.

## Private capture check

Read T09 in renderer coordinates from the rest assembly and each of the
20 body compositions. Match by original vertex index to frame 240 skin
weights, omitting the first eight fitting vertices. For each point with
640 < y < 1110 mm, classify it as arm if the sum of the humerus, radius,
ulna, carpal, metacarpal and hand phalanx weights exceeds 0.5. Count an
arm vertex with field weight below 1 or a non-arm vertex above 0 as a
mismatch. The counts below use a CPU evaluation of the shader equations.

| Body fat | Previous stature, arm | Previous stature, other | Previous composition, other | Shared field, all mismatches |
| --- | ---: | ---: | ---: | ---: |
| 12% | 926 | 428 | 1259 | 0 |
| 22% | 939 | 616 | 1581 | 0 |
| 32% | 967 | 1304 | 2122 | 0 |

All 21 source captures had zero mismatches in that band. This check
does not assess the continuous shoulder blend or prove there are no
collisions in animation. The medial elbow prominence around 1118 mm
already occurs on the source skin and coincides with the distal humerus.
No joint or tissue was sculpted to conceal it.
