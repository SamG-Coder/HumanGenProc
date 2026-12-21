# The recorded walk in the hybrid studio

Choose **Motion → Walk**. Pause or scrub the timeline, then switch between **Layers → Skeleton** and **Exterior**. These views share the same time, camera and bone transforms. Skeleton and Bones & muscles show the complete pelvis. These isolated views omit the garment and its fitting volume. The rest thigh fit switches off during motion to preserve the recorded walk. Every body view retains opaque coverage.

## Where the restriction came from

The earlier browser preview estimated the knee bend from rest height. A second problem survived replacing that approximation with the exact Blender skin groups. The upstream skin study applied a broad pelvic pin after calculating the tissue weights. It assigned parts of both moving thighs to the pelvis. At 710 mm in the original 12% shape the inner band carried roughly 98% hip influence. Comparing the browser against that later skin in isolation rewarded the same error.

The split studio now uses the 165 control channels from the 60 Hz skeleton action in `PSN511-walking.blend`. The source walk retargeted the OpenSim subject01 trial. It is an animation of the reconstruction. No observation of the medieval individual's gait exists in these inputs.

* The source marks left contacts at 46, 119 and 192. Playback uses 73 samples per stride, starting at 46. A 19-sample transition blends adjacent recorded strides in control space for continuous looping. The evaluated hip, femur, patella, tibia, fibula and talus endpoints matched the source through frame 100. The largest difference in the transition, including the closing sample, was 26.37 mm.
* The tissue recovery matches the original coordinates and pinned weights for 12,385 candidate vertices. It repeats the preceding 130 diffusion iterations on the original triangle connections. Only previously lost femoral influence can be recovered from the two hip groups. The remaining channels keep their original values.
* Transferring the entire upstream difference produced intersections involving 430 vertices. The offline fit finds these points on the uncut surface at both composition endpoints. It attenuates the transfer smoothly near them and searches widths scaled to the measured hip spacing. A width of 43.834 mm was the first tested setting with no intersections. This is an engineering fit to this mesh and walk.
* BlenderCLI evaluates the result in memory. It checks the unchanged base positions, topology, bone names, draw order, 180 bone transforms and both source hashes. The final correction affects 11,955 pre-mask vertices and 4,238 vertices in the protected T09 stream. It changes no rest mesh, joint centre, bone length or animation key in either saved file.

## Checks on the current study

Both sides below use identical skeletal motion. The offset measures how far each skin point moves from the position it would occupy if rigidly attached to its femur. Real tissue can slide. A smaller offset tests recovery of the leg's motion and cannot establish anatomical accuracy.

| 14% body fat, rest height 575–625 mm, all 73 poses | Original skin, p95 | Corrected skin, p95 | GPU vs corrected Blender, p95 |
| --- | ---: | ---: | ---: |
| Right, 671 points per pose | 58.005 mm | 8.911 mm | 0.091 mm |
| Left, 685 points per pose | 57.327 mm | 6.054 mm | 0.117 mm |

* Blender's bounding volume hierarchy found no non-adjacent triangle intersections in the 37,370 tested hip and upper-leg triangles across 73 samples at each integer body-fat setting from 12% to 32%. This tests the uncut, skinned geometry. It excludes hands, other tissues, cloth and continuous times between samples.
* Native WebGPU readback compared 9,833,173 protected anatomical positions with the corrected Blender evaluation at 14%. The p95 distance was 0.0395 mm and the peak was 1.1502 mm. The shader omits Blender's post-armature skin tension modifier. The knee p95 distances were 0.151 and 0.154 mm.
* All 134,709 skin rows, including the eight fitting helpers, were bit-identical across the entire stride with and without garment rows. The 325 elastic rim and closure anchors followed their attachments with zero measured drift. Free panel relaxation reached 18.084 mm at peak.
* Both detail levels matched the source triangle inventory and the bounds of all 67 pages for the 180 recorded rigid meshes within 0.001 mm. The shader uses one transform per bone even across page boundaries. Dentition and ear ossicles follow the cranium. Optional internal soft tissues without corresponding skin indices still use a 10 mm spatial transfer and can diverge from their Blender deformations.

## Runtime behaviour and limits

The first Walk request loads a separate 8,497,604-byte private table. It contains the clip, group memberships, draw ranges, attachment and contact data. Design and the other previews can open without requesting it. The table is authenticated by size and SHA-256. A missing or corrupt table leaves the character at rest with a retry action. Playback can reuse the table after a body change. A replacement renderer requests its own copy. The native and combined previews retain their existing fitted walk unless supplied with the recording.

The character drives the garment in one direction. The WebGPU pass uses nearest-triangle attachments, 12 iterations of edge and curvature relaxation and local contact planes. It recomputes normals after movement. The solver starts each pose from the same attachment state to make scrubbing repeatable. The approach uses the constraint projection idea in [Müller et al., Position Based Dynamics](https://matthias-research.github.io/pages/publications/posBasedDyn.pdf). Material coefficients are estimates. It has no velocity history or general cloth self-collision solver. The [SIGGRAPH skinning course](https://skinning.org/automatic-methods.pdf) covers the distinction between fitting the motion of a surface and assigning joint trajectories.

## Rebuild the private recording

Use a local checkout with the pinned private assembly, its composition files, the original sibling study directories and a verified generated bake. The first argument to the tissue step is the directory containing the PSN511 studies. Run the Blender steps through BlenderCLI and the Python steps with NumPy and SciPy. Keep all extracted data under the ignored local directory. Use a fresh work directory when comparing runs.

~~~powershell
$study = Read-Host 'Local parent of the PSN511 study directories'
$blender = Read-Host 'BlenderCLI executable path'
$scene = Join-Path $study 'PSN511-registration/Groom.blend'
$work = '.local/skeleton-original'
cargo test --release --locked -p human-body-render capture_walk_attachment -- --ignored
& $blender tools/assembly/extract_walk.py $scene $work
python tools/assembly/walk_tissue.py $study $work
& $blender tools/assembly/walk_contacts.py $work
& $blender tools/assembly/extract_walk.py $scene $work --corrected
& $blender tools/assembly/audit_hip_fit.py $scene $work
python tools/assembly/pack_walk.py $work
cargo test --release --locked -p human-body-render replay_skin_against_blender -- --ignored --nocapture
python scripts/build_hybrid.py .local/verified --from-bake .local/column-lto
python tools/assembly/audit_walk.py $work .local/verified
~~~

The native readback uses the work path shown above. If a verified table is already available, the builder accepts it directly with the `--walk` option. Only the packed table belongs in the private installed studio. The running application needs neither Blender nor the offline source files. The [browser checks](exterior.md#reproduction) exercise delayed requests, cancellation, recovery, skeletal isolation and restoration at the same time.
