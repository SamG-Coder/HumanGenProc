# Offline armature driver replay

This test takes the 165 control values from nine Blender POSE frames and computes every armature driver channel independently in Rust. The source is the [frozen Groom model](../reference/README.md) and its [validated rig census](../rig/README.md). The test switches from REST to POSE in memory without saving the file. Source and census hashes are mandatory.

| Channel | Per frame | Largest absolute difference |
|---|---:|---:|
| Local Euler angle | 337 | 8.936 × 10⁻⁸ rad |
| Local translation | 92 | 1.721 × 10⁻⁶ mm |
| Auxiliary scalar from linear curves | 120 | 4.140 × 10⁻⁶ in source units |

The pinned run compared 4,941 scalar values at frames 1, 35, 105, 210, 240, 255, 273, 310 and 450 with zero failures. The acceptance bound per scalar is 0.00001 + 0.000001 × absolute expected value. Inputs are checked against the archived limits with 0.00001 allowance for storage rounding. Auxiliary outputs span multiple units and cannot represent a world-space error.

The private program has a 165-row control table with IDs, units and limits. Each following driver record carries a target class, checked postfix operations, then zero or more interpolation knots. References are slot numbers into controls or earlier drivers. Frame records contain control inputs followed by independent Blender results. The Rust evaluator takes only the controls as initial values and feeds its own outputs forward. The adjacent targets file maps slots to pose paths and indices. The compiler accepts a narrow arithmetic syntax tree and emits data. Neither program executes expression strings. Keep both files outside Git.

This validates local channel arithmetic for sampled poses. Many controls may be stationary. Keyframed control generation, constraint evaluation, world transforms, tissue deformation, character appearance and the complete Blender animation system are outside this test. The evaluator is offline and has no connection to the render loop.

## Reproduction

Use the earlier private rig census and the same BlenderCLI build. The output directory must be fresh.

```powershell
New-Item -ItemType Directory -Force .local/driver
rustc --edition 2024 --test tools/driver/replay.rs -o .local/driver/tests.exe
& ./.local/driver/tests.exe
& $env:BLENDERCLI_EXE tools/driver/compile.py "$env:STUDY_DIR/Groom.blend" .local/rig/run1/rig.json .local/driver/run1
if ($LASTEXITCODE) { throw "Driver extraction failed" }
rustc --edition 2024 tools/driver/replay.rs -o .local/driver/run.exe
& ./.local/driver/run.exe .local/driver/run1/program.txt
```
