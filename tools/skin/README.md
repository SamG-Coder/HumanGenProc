# Skin response at evaluated vertices

The private extractor opens the [frozen assembly](../reference/README.md) in a disposable BlenderCLI background process. It copies the active skin material’s Base Color and Roughness node branches to point fields in Geometry Nodes. The original file hash and evaluated vertex positions must remain unchanged. An alternate control sweep also evaluates the original drivers in memory. No images or individual coordinates are published.

From the repository root with the pinned source and executable available, run

~~~powershell
& $env:BLENDERCLI_EXE tools/skin/extract.py "$env:STUDY_DIR/Groom.blend"
if ($LASTEXITCODE) { throw "Skin sampling failed" }
cargo test -p human-skin -- --include-ignored --nocapture
~~~

## Inputs

The frame-240 mesh contains 134,709 vertices. Each record in the ignored .local/skin/attributes.bin has eleven little-endian float32 values in evaluated vertex order. These are vascular response, pulse lag, orbital texture falloff, three rest grain coordinates in mm, broad noise, fine noise, medium noise, pore distance and bump noise. Blender evaluates its own procedural noise and Voronoi nodes. The pinned digest prevents silent substitution.

|Rig control|Range|Stored scene|Alternate test|
|---|---|---|---|
|Skin perfusion|−0.8 to 0.8|0.18|−0.8|
|Oxygenated colour mix|0 to 1|0.78|0|
|Pulse amount|0 to 0.1|0.018|0.1|
|Pulse bpm|40 to 190|90|173|
|Timing fps|1 to 240|30|57|

The stored controls supersede the earlier skin study's reset values. Rust evaluates the frame-driven pulse minus local lag, multiplies the result plus perfusion by regional response and blends the two colour shift vectors from the Blender node sockets. A linear pigment ramp supplies baseline colour. Orbital masking adds local noise and eased pore contrast. Oxygenated colour mix is a visual blend. The controls cannot establish a person's blood oxygen level or circulation.

## Checks and limitations

The two local comparison files contain scene-linear RGB and roughness at every vertex. At both settings the maximum absolute colour difference was 1.20 × 10⁻⁷ or less. Roughness agreed exactly. These are point comparisons on one topology at one pose. Texture interpolation, bump derivatives, subsurface scattering, lighting and tone mapping require separate render checks. Never apply colour to concealed material slots or override the renderer’s garment coverage.
