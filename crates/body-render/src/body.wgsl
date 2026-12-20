struct Scene {
    right: vec4f,
    up: vec4f,
    eye: vec4f,
    origin: vec4f,
}
@group(0) @binding(0) var<uniform> camera: Scene;

struct Vertex {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) colour: vec4f,
}

@vertex fn vs(@location(0) position: vec3f, @location(1) normal: vec4f,
              @location(2) colour: vec4f) -> Vertex {
    let view = mat3x3f(camera.right.xyz, camera.up.xyz, camera.eye.xyz);
    let p = (position - camera.origin.xyz) * view;
    var out: Vertex;
    out.clip = vec4f(p.xy * vec2f(camera.right.w,camera.up.w), 0.5 - p.z * camera.eye.w, 1.);
    out.normal = normal.xyz * view;
    out.colour = colour;
    out.world = position;
    return out;
}

@fragment fn fs(v: Vertex) -> @location(0) vec4f {
    // Neither layer selection nor camera changes can remove coverage.
    // The rectangular guard hides silhouette. The box test protects
    // fragments independently including triangles that cross the boundaries.
    if v.colour.w < 0.1 || (v.world.y >= 0.52 && v.world.y <= 1.10 &&
        abs(v.world.x) <= 0.25 && abs(v.world.z) <= 0.255) {
        return select(vec4f(0.,0.10224,1.,1.), vec4f(0.,90./255.,1.,1.), camera.origin.w > 0.5);
    }
    let n = v.normal * inverseSqrt(max(dot(v.normal,v.normal), 1e-8));
    let light = normalize(vec3f(-0.52, 0.76, 0.65));
    let normal = select(-n,n,n.z >= 0.);
    let key = max(dot(normal,light)*0.73+0.27,0.);
    let fill = max(dot(normal, normalize(vec3f(0.87,0.1,-0.3))),0.);
    let spec = pow(max(dot(normal,normalize(light+vec3f(0.,0.,1.))),0.),35.);
    let albedo = v.colour.rgb;
    var c = albedo * (0.235 + key*0.86) + fill * vec3f(0.09,0.132,0.18) + 0.07 * spec;
    if v.colour.w < 0.8 { c = albedo; }
    if camera.origin.w > 0.5 {
        c = select(1.055 * pow(c,vec3f(1./2.4))-0.055, c*12.92, c <= vec3f(0.0031308));
    }
    return vec4f(c,1.);
}
