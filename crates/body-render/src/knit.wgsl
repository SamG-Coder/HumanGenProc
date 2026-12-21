// Integrate one periodic thread over the pixel. As the pattern approaches
// two pixels per repeat, keep only its average coverage.
fn pinstripe(u: f32, width: f32) -> f32 {
    let duty = 0.085;
    let span = max(width, 0.0001);
    let ends = u + 0.5 * duty + vec2f(-0.5, 0.5) * span;
    let area = duty * floor(ends) + min(fract(ends), vec2f(duty));
    return mix((area.y - area.x) / span, duty, smoothstep(0.30, 0.50, span));
}

fn knit(v: Vertex, normal: vec3f, light: vec3f, style: vec4f) -> vec4f {
    let uv = v.params.ba;
    // The caller measures this before any non-uniform discard or branch.
    let pixel = v.fibre;
    let elastic = saturate(v.params.g);
    let rough = saturate(v.params.r);

    // The pattern cutter supplies relative shades for the panels, folded
    // edges and raised thread. Apply those values to the selected sRGB dye.
    let srgb = style.yzw;
    let dye = select(pow((srgb + 0.055) / 1.055, vec3f(2.4)),
                     srgb / 12.92, srgb <= vec3f(0.04045));
    let luma = vec3f(0.21, 0.72, 0.07);
    let ink = vec3f(10., 14., 22.) / 255.;
    let shade = clamp(dot(v.colour, luma) / dot(ink, luma), 0., 2.25);
    let peak = max(dye.r, max(dye.g, dye.b));
    var cloth = dye * shade / (1. + max(shade - 1., 0.) * peak);

    let brightness = dot(dye, luma);
    let pale = smoothstep(0.20, 0.62, brightness);
    let thread = mix(vec3f(0.68, 0.81, 0.93), vec3f(0.03, 0.05, 0.09), pale);
    // Keep the elastic and cuff free of panel colours and pinstripes.
    let field = (1. - elastic) * (1. - smoothstep(0.93, 0.94, uv.y));
    if style.x == 1. {
        // Sport follows the darker side inserts and the raised piping.
        let side = (1. - smoothstep(0.7, 1., shade)) * field
            * (1. - smoothstep(0.15, 0.19, abs(uv.x - 0.5)));
        let vivid = saturate(1.8 * dye + 0.65 * (dye - brightness) + vec3f(0.01, 0.03, 0.06));
        cloth = mix(cloth, mix(vivid, dye * 0.42, pale), side);
        cloth = mix(cloth, thread, 0.72 * smoothstep(1.55, 2.12, shade));
    } else if style.x == 2. {
        let stripe = pinstripe(28. * uv.x + 0.5, 28. * pixel.x);
        cloth = mix(cloth, thread, 0.24 * stripe * field);
    }

    // Curved courses over vertical wales in the jersey, wider ribs in
    // the elastic. Fade each frequency before it can alias at grazing angles.
    let count = vec3f(384., 280., 192.);
    let footprint = pixel.xyx * count;
    let weight = 1. - smoothstep(vec3f(0.20), vec3f(0.48), footprint);
    var weave = 1.;
    if any(weight > vec3f(0.)) {
        let angle = 6.2831853 * uv.xyx * count;
        let wale = cos(angle.x) * weight.x;
        let bend = 1.2 * wale * (1. - smoothstep(0.22, 0.47, footprint.x + footprint.y));
        let jersey = 0.08 * wale + 0.06 * cos(angle.y + bend) * weight.y;
        let rib = 0.13 * cos(angle.z) * weight.z;
        weave += mix(jersey, rib, elastic);
    }

    // Broad reflection from the yarn and soft grazing sheen from the nap.
    let up = dot(normal, vec3f(camera.right.y, camera.up.y, camera.eye.y));
    let fill = mix(vec3f(0.23, 0.24, 0.27), vec3f(0.47, 0.50, 0.57), 0.5 + 0.5 * up);
    let key = saturate((dot(normal, light) + 0.16) / 1.16);
    let diffuse = fill + key * vec3f(0.78, 0.72, 0.65);
    let halfway = unit(light + vec3f(0., 0., 1.));
    let reflection = pow(saturate(dot(normal, halfway)), 28. - 24. * rough);
    let edge = 1. - normal.z;
    let sheen = reflection * key * mix(0.018, 0.002, rough)
        + 0.016 * edge * edge * edge * (0.35 + 0.65 * key);
    return vec4f((cloth * diffuse + vec3f(0.92, 0.96, 1.) * sheen) * weave, 1.);
}
