// Rows of the imported millimetre transform occupy columns of each WGSL
// matrix. The last column selects Cartesian, principal-axis or fan grain.
@group(0) @binding(0) var<storage, read_write> words: array<u32>;
@group(0) @binding(1) var<storage, read> spans: array<vec2u>;
@group(0) @binding(2) var<storage, read> frames: array<mat4x4f>;

fn grain_position(p: vec3f, id: u32) -> vec3f {
    let world = vec3f(p.x, -p.z, p.y) * 1000.0;
    if id == 0u { return world; }
    let f = frames[id];
    let q = (vec4f(world, 1.0) * f).xyz;
    if f[3].x == 2.0 {
        let depth = max(25.0, -q.z);
        return vec3f(atan2(q.xy, vec2f(depth)) * 100., depth * 0.032);
    }
    return q;
}

// Each span stops before its draw's indices. No vertex has two writers.
// Classified words above the optical range are generated exactly once.
// Subsequent orbit, visibility and composition edits reuse the GPU buffer.
@compute @workgroup_size(128)
fn shade(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) lane: u32) {
    let span = spans[group.x];
    if lane >= span.y { return; }
    let start = span.x + 6u * lane;
    let code = words[start + 4u];
    let kind = code >> 24u;
    if kind < 17u || kind > 32u { return; }
    let profile = kind - 16u;
    let payload = code & 0xffffu;
    let point = bitcast<vec3f>(vec3u(words[start], words[start + 1u], words[start + 2u]));
    let offset = words[start + 5u];
    let q = bitcast<vec3i>(vec3u(offset) << vec3u(22u, 12u, 2u)) >> vec3u(22u);
    let rest = point + vec3f(q) * (1. / 256000.);
    let p = grain_position(rest, select(payload, 0u, profile == 3u));
    let rgb = tissue_rgb(profile, p, f32(payload) / 65535.);
    words[start + 4u] = pack4x8unorm(vec4f(rgb, 1.0));
    // Frames 580 and 581 are the paired genioglossus. Preserve that
    // distinction from orbicularis fibres at the same depth. Profile 3
    // stores an insertion weight instead of a mesh identifier.
    let lingual = profile != 3u && (payload == 580u || payload == 581u);
    words[start + 5u] = select(0xff00u,0x1ff00u,lingual) | ((code >> 16u) & 255u);
}
