# Ocular material comparison

The [ocular palette](../../crates/body-render/src/pages/ocular.rs) uses the actual material assignments of both eyes in the pinned scene. Run the following with the same BlenderCLI and local study as the [assembly pack](../assembly/README.md).

~~~powershell
& $env:BLENDERCLI_EXE tools/ocular_material/audit.py "$env:STUDY_DIR/Groom.blend"
cargo test -p human-body-render --release --lib ocular -- --include-ignored
~~~

The probe opens the original scene read-only, hashes the source before loading and prints the relevant material sockets and per-ring opacity statistics. The Rust test checks all 24 optical and lining meshes. The source has apertures in the two irises and dark retinae behind them. There is no separate pupil mesh in this assembly.

| Blender source | Display translation |
|---|---|
| integrate.py | Scene-linear RGB and roughness for iris, sclera and retina. Clear media transmit in the viewport without internal refraction. The clear film uses the cornea overlay. |
| lining.py and corners.py | The 13 marginal rings use the depth attribute and the original three-stop B-spline colour ramp. The coat is approximate. |
| corners.py | The 49 bulbar rings use median opacity per ring, quantised to eight bits. Maximum within-ring variation relative to the median was 0.03819 in absolute opacity before quantisation. |

The viewport keeps the original triangulated geometry and the [known right zonular placement defect](../eyes/README.md). Shading is a real-time approximation. It does not reproduce the Cycles multi-bounce transmission and reflection model. The diagnostic shader palette cannot establish a historical iris colour.
