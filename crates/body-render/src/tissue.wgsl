// Groom.blend linear base colour. Inputs are the original point-domain
// "Rest grain" coordinates in millimetres and the optional "Insertion blend".
// Profile ordinals match capture-codec's material ramps.

fn tissue_hash_step(x: vec4u, y: vec4u, rotation: u32) -> vec4u {
    return (x ^ y) - ((y << vec4u(rotation)) | (y >> vec4u(32u - rotation)));
}

// Bob Jenkins' lookup3 finalizer for three words, seed 13. Evaluate the
// four corners of one z slice together, in 00, 10, 01, 11 order.
fn tissue_slice(cell: vec3u, t: vec3f) -> vec4f {
    let sx = vec4u(0u, 1u, 0u, 1u);
    let sy = vec4u(0u, 0u, 1u, 1u);
    var a = vec4u(cell.x) + sx;
    var b = vec4u(cell.y) + sy;
    var c = vec4u(cell.z);
    c = tissue_hash_step(c, b, 14u);
    a = tissue_hash_step(a, c, 11u);
    b = tissue_hash_step(b, a, 25u);
    c = tissue_hash_step(c, b, 16u);
    a = tissue_hash_step(a, c, 4u);
    b = tissue_hash_step(b, a, 14u);
    c = tissue_hash_step(c, b, 24u);

    let h = c & vec4u(15u);
    let dx = vec4f(t.x) - vec4f(sx);
    let dy = vec4f(t.y) - vec4f(sy);
    let u = select(dx, dy, h >= vec4u(8u));
    let yz = select(dy, vec4f(t.z), h >= vec4u(4u));
    // Gradients 12 and 14 use x in place of z.
    let v = select(yz, dx, (h & vec4u(13u)) == vec4u(12u));
    let sign_u = h << vec4u(31u);
    let sign_v = (h & vec4u(2u)) << vec4u(30u);
    return bitcast<vec4f>(bitcast<vec4u>(u) ^ sign_u)
         + bitcast<vec4f>(bitcast<vec4u>(v) ^ sign_v);
}

fn tissue_noise(p: vec3f) -> f32 {
    let ip = floor(p);
    let cell = bitcast<vec3u>(vec3i(ip)) + vec3u(0xdeadbeefu + 12u + 13u);
    let t = p - ip;
    let fade = t * t * t * (t * (6.0 * t - 15.0) + 10.0);
    let lo = tissue_slice(cell, t);
    let hi = tissue_slice(cell + vec3u(0u, 0u, 1u), t - vec3f(0.0, 0.0, 1.0));
    let x = (1.0 - fade.x) * vec4f(lo.xz, hi.xz) + fade.x * vec4f(lo.yw, hi.yw);
    let y = (1.0 - fade.y) * x.xz + fade.y * x.yw;
    return 0.982 * ((1.0 - fade.z) * y.x + fade.z * y.y);
}

// All source nodes use normalised 3D fBM, lacunarity 2 and no distortion.
// Detail 3 includes the base octave. Fractional detail interpolates the
// separately normalised totals on each side of the integer boundary.
fn tissue_fbm(p: vec3f, roughness: f32, detail: f32) -> f32 {
    let w2 = roughness * roughness;
    let w3 = w2 * roughness;
    let w4 = w3 * roughness;
    let sum = tissue_noise(p) + roughness * tissue_noise(p * 2.0)
            + w2 * tissue_noise(p * 4.0) + w3 * tissue_noise(p * 8.0);
    let weights = 1.0 + roughness + w2 + w3;
    let four = 0.5 * sum / weights + 0.5;
    if detail == 3.0 { return four; }
    let five = 0.5 * (sum + w4 * tissue_noise(p * 16.0)) / (weights + w4) + 0.5;
    if detail == 4.0 { return five; }
    return mix(four, five, detail - 3.0);
}

// Exact f32 endpoints from the connected linear ColorRamp nodes.
const TISSUE_DARK = array<vec3f, 16>(
    vec3f(0.13013647, 0.008568126, 0.01850022), // Muscle
    vec3f(0.4072402, 0.25015828, 0.18447499), // Cord
    vec3f(0.31, 0.044, 0.027), // Insertion
    vec3f(0.3277781, 0.009134059, 0.015996294), // Artery
    vec3f(0.022173885, 0.039546236, 0.08865558), // Vein
    vec3f(0.18116425, 0.23074006, 0.05780543), // Lymph
    vec3f(0.65140563, 0.30054379, 0.05780543), // Nerve
    vec3f(0.052860647, 0.08865558, 0.04231141), // Bile
    vec3f(0.5332764, 0.23074006, 0.034339808), // Fat
    vec3f(0.47932017, 0.17144111, 0.122138776), // Organ
    vec3f(0.47932017, 0.14995979, 0.09758735), // Bowel
    vec3f(0.5028865, 0.23074006, 0.18116425), // Brain
    vec3f(0.29177064, 0.39675522, 0.38132602), // Cartilage
    vec3f(0.2195262, 0.01850022, 0.034339808), // Heart
    vec3f(0.08021982, 0.0129830325, 0.02121901), // Liver
    vec3f(0.39675522, 0.093058966, 0.107023105), // Lung
);
const TISSUE_LIGHT = array<vec3f, 16>(
    vec3f(0.54572445, 0.08021982, 0.052860647), // Muscle
    vec3f(0.92158186, 0.8148466, 0.61049557), // Cord
    vec3f(0.61, 0.51, 0.42), // Insertion
    vec3f(0.76815116, 0.08437621, 0.04231141), // Artery
    vec3f(0.09084171, 0.19806932, 0.35640013), // Vein
    vec3f(0.5394795, 0.6239604, 0.20507874), // Lymph
    vec3f(1.0, 0.70837575, 0.25015828), // Nerve
    vec3f(0.3277781, 0.34191442, 0.063010015), // Bile
    vec3f(1.0, 0.7230551, 0.23074006), // Fat
    vec3f(0.69387174, 0.27889428, 0.18447499), // Organ
    vec3f(0.8879231, 0.45641103, 0.30946892), // Bowel
    vec3f(0.8796224, 0.57758045, 0.39157248), // Brain
    vec3f(0.76815116, 0.7991027, 0.6795425), // Cartilage
    vec3f(0.57112485, 0.070360094, 0.064803265), // Heart
    vec3f(0.2158605, 0.033104766, 0.026241222), // Liver
    vec3f(0.65140563, 0.23074006, 0.2195262), // Lung
);

fn tissue_rgb(profile: u32, p: vec3f, insertion: f32) -> vec3f {
    if profile < 1u || profile > 16u { return vec3f(0.0); }
    let dark = TISSUE_DARK[profile - 1u];
    let light = TISSUE_LIGHT[profile - 1u];
    // Blender measures the ramp factor from the upper stop.
    if profile == 3u {
        return mix(light, dark, clamp(1.0 - insertion, 0.0, 1.0));
    }
    let single = profile >= 4u && profile <= 9u;
    let muscle = profile <= 2u;
    let coarse_scale = select(select(0.041, 0.36, muscle), 0.22, single);
    let coarse = tissue_fbm(p * coarse_scale, 0.59, select(4.0, 3.0, single));
    let stop = select(vec2f(0.15, 0.85), vec2f(0.26, 0.74), single);
    let factor = clamp((coarse - stop.y) / (stop.x - stop.y), 0.0, 1.0);
    let colour = mix(light, dark, factor);
    if single { return colour; }
    let fine = tissue_fbm(p * select(0.86, 1.55, muscle), 0.5, 3.1);
    let strength = select(0.11, 0.27, muscle);
    return colour * (1.0 - strength + strength * fine);
}
