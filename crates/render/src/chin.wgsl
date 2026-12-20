struct Scene {
    right: vec4f,
    up: vec4f,
    eye: vec4f,
    origin: vec4f,
}
@group(0) @binding(0) var<uniform> camera: Scene;

struct Vertex {
    @builtin(position) clip: vec4f,
    @location(0) local_mm: vec3f,
    @location(1) normal: vec3f,
    @location(2) params: vec3f,
}

@vertex fn vs(@location(0) position: vec3f, @location(1) direction: vec3f,
              @location(2) params: vec3f) -> Vertex {
    let view = mat3x3f(camera.right.xyz, camera.up.xyz, camera.eye.xyz);
    let local = position - camera.origin.xyz;
    let axis = direction * view;
    let side = vec2f(-axis.y, axis.x) * inverseSqrt(max(dot(axis.xy,axis.xy), 1e-8));
    let p = local * view;
    // A signed half-width of zero identifies skin. Fibre widths are in metres.
    let offset = side * params.x;
    var out: Vertex;
    out.clip = vec4f((p.xy + offset) * vec2f(camera.right.w,camera.up.w),
                     0.5 - p.z * camera.eye.w, 1.);
    out.normal = axis;
    out.local_mm = local * 1000.;
    out.params = vec3f(sign(params.x), params.yz);
    return out;
}

fn noise(p: vec3f) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q,q.yzx + 33.33);
    return fract((q.x+q.y)*q.z);
}

@fragment fn fs(v: Vertex, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let n = normalize(v.normal);
    let light = normalize(vec3f(-0.55, 0.76, 0.61));
    let halfv = normalize(light + vec3f(0.,0.,1.));
    var c: vec3f;
    if (v.params.z < 0.) {
        let normal = select(-n,n,front);
        let pores = noise(floor(v.local_mm*5.0)) - 0.5;
        let pigment = sin(dot(v.local_mm, vec3f(0.24,0.1,0.5)));
        let albedo = vec3f(0.61,0.292,0.16) * (1. + pores*0.11 + pigment*0.024);
        let key = max(dot(normal,light)*0.74+0.26,0.);
        let rim = pow(max(0.,1.-abs(normal.z)),3.);
        let spec = pow(max(dot(normal,halfv),0.),36.);
        let shade = mix(1.,0.72,v.params.y);
        c = albedo * (0.28 + key*0.86) * shade + vec3f(0.085)*spec
            + rim * vec3f(0.09,0.128,0.16);
    } else {
        let cross_section = sqrt(max(0.,1.-v.params.x*v.params.x));
        let cos_h = dot(n,halfv);
        let glint = pow(max(0.,1.-cos_h*cos_h),18.);
        let tone = (0.52 + v.params.z * 1.05) * (0.53 + v.params.y*0.47);
        c = tone * (vec3f(0.043,0.018,0.009) + vec3f(0.092,0.077,0.062)*glint)
            * (0.55 + 0.45 * cross_section);
    }
    // Desktop output is sRGB. Browser swap chains commonly require manual encoding.
    if (camera.origin.w > 0.5) {
        c = select(1.055 * pow(c,vec3f(1./2.4))-0.055, c*12.92, c <= vec3f(0.0031308));
    }
    return vec4f(c,1.);
}
