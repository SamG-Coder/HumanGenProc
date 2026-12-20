// Median sRGB (170,118,92) of the reference abdomen above the guard,
// converted to linear colour. No concealed surface is sampled.
const privacy_colour = vec3f(0.40197778,0.18116424,0.10702310);

struct Scene {
    right: vec4f,
    up: vec4f,
    eye: vec4f,
    origin: vec4f,
    viewport: vec4f,
    guard_low: vec4f,
    guard_high: vec4f,
}
@group(0) @binding(0) var<uniform> camera: Scene;
@group(0) @binding(1) var resolved: texture_2d<f32>;
@group(0) @binding(3) var softened: texture_2d<f32>;
@group(0) @binding(2) var depths: texture_depth_multisampled_2d;

struct Vertex {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) colour: vec3f,
    @location(3) params: vec4f,
    @location(4) @interpolate(flat) material: u32,
    @location(5) @interpolate(linear, centroid) fibre: vec2f,
}

fn unit(n:vec3f) -> vec3f {
    return n * inverseSqrt(max(dot(n,n),1e-12));
}

@vertex fn vs(@location(0) position: vec3f, @location(1) normal: vec4f,
              @location(2) colour: vec4f, @location(3) params: vec4f) -> Vertex {
    let view = mat3x3f(camera.right.xyz, camera.up.xyz, camera.eye.xyz);
    let p = (position - camera.origin.xyz) * view;
    var out: Vertex;
    out.normal = normal.xyz * view;
    out.colour = colour.rgb;
    out.params = params;
    out.world = position;
    out.material = u32(round(colour.w * 255.));
    let scale = vec2f(camera.right.w,camera.up.w);
    var xy = p.xy * scale;
    // Reconstruct signed width in metres before expanding each ribbon.
    // Small fibres retain their projected area through fractional coverage.
    if out.material == 7u {
        let radius = (round(abs(normal.w)*127.)-1. + params.w) * (0.00025/126.);
        let px = radius * scale.y * camera.viewport.y * 0.5;
        let half_px = max(0.72,px);
        let side = unit(vec3f(-out.normal.y,out.normal.x,0.)).xy;
        xy += side * sign(normal.w) * half_px * 2. / camera.viewport.xy;
        out.fibre = vec2f(sign(normal.w),px/half_px);
    }
    out.clip = vec4f(xy, 0.5 - p.z * camera.eye.w, 1.);
    return out;
}

@fragment fn fs(v: Vertex, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    // No layer, camera or material can remove the privacy guard.
    if v.material == 0u || (all(v.world >= camera.guard_low.xyz) &&
        all(v.world <= camera.guard_high.xyz)) {
        return vec4f(privacy_colour,1.);
    }
    if v.material == 9u { discard; }
    let n = unit(v.normal);
    let normal = select(-n,n,n.z >= 0.);
    let basis=mat3x3f(camera.right.xyz,camera.up.xyz,camera.eye.xyz);
    let light = unit((vec3f(-2.037,3.275,2.4656)-v.world)*basis);
    let h = normalize(light+vec3f(0.,0.,1.));
    let edge = pow(max(0.,1.-normal.z),4.);
    let rough = clamp(v.params.r,0.08,1.);
    if v.material == 7u {
        let tangent_h = dot(n,h);
        let glint = pow(max(0.,1.-tangent_h*tangent_h),mix(48.,6.,rough));
        let shade = 0.62+0.38*sqrt(max(0.,1.-v.fibre.x*v.fibre.x));
        let coverage = min(1.,v.fibre.y*1.58) * (1.-smoothstep(0.76,1.20,abs(v.fibre.x)));
        return vec4f((v.colour + 0.047*glint)*shade,coverage);
    }
    if v.material == 2u || v.material == 5u {
        // The eye behind a clear cornea remains visible. Approximate softbox
        // reflection with a narrow key and a cooler secondary catchlight.
        if !front { discard; }
        let r = reflect(vec3f(0.,0.,-1.),normal);
        let primary = smoothstep(0.979,0.997,dot(r,light));
        let secondary = smoothstep(0.982,0.998,dot(r,normalize(vec3f(0.58,0.2,1.))));
        let reflection = primary*0.85 + secondary*0.36 + edge*0.4;
        let f0 = pow((1.376-1.)/(1.376+1.),2.);
        let base = select(f0,v.params.a,v.material==5u);
        let tint = select(vec3f(0.48,0.62,0.73),v.colour,v.material==5u);
        return vec4f(mix(tint,vec3f(1.),primary),clamp(base+reflection,0.,1.));
    }
    let skin = v.material == 1u;
    let wrap = select(0.09,0.26,skin);
    let sky = 0.5 + 0.5*normal.y;
    let ambient = mix(vec3f(0.085,0.065,0.061),vec3f(0.16,0.20,0.27),sky);
    var diffuse=ambient;
    var gloss=vec3f(0.);
    // Positions, energy, diameter and colour of the five disk lights
    // in tools/appearance/lights.json. This is an analytic broad-lobe
    // approximation; shadow contacts are computed in screen space.
    let lamp=array<vec4f,5>(
        vec4f(-2.037,3.275,2.4656,184.4164),
        vec4f(2.328,1.2962,2.8342,26.3452),
        vec4f(-0.873,-0.896,1.7284,6.96266),
        vec4f(-2.3474,1.4708,-2.4038,67.7448),
        vec4f(1.9788,3.2168,-1.686,195.7072));
    let colour=array<vec4f,5>(
        vec4f(1.,0.785,0.551,1.66646),
        vec4f(0.62,0.775,1.,2.3474),
        vec4f(1.,0.59,0.29,1.3968),
        vec4f(0.72,0.77,0.68,1.0476),
        vec4f(0.53,0.8,1.,1.1446));
    for(var i=0;i<5;i++){
        let d=(lamp[i].xyz-v.world)*basis;
        let l=unit(d);
        let power=lamp[i].w/dot(d,d)*0.074;
        let angular=colour[i].a*colour[i].a/(4.*dot(d,d));
        let rad=colour[i].rgb*power;
        let weight=max((dot(normal,l)+wrap)/(1.+wrap),0.);
        diffuse+=weight*rad;
        let reflected=unit(l+vec3f(0.,0.,1.));
        let spread=max(0.01,0.13*rough*rough+angular*0.34);
        let spec=pow(clamp(dot(normal,reflected),0.,1.),1./spread);
        gloss+=rad*spec*(0.005+0.05*edge)/spread;
    }
    let surface = v.colour*diffuse*v.params.g + gloss;
    // The calibrated linear-light response compresses the red shoulder.
    // Stronger cool fill survives at grazing angles.
    let c = select(surface,surface*vec3f(1.005,1.025,1.07) /
        (1.+surface*vec3f(0.26,0.12,0.10)), skin);
    if v.material==3u || v.material==6u {
        return vec4f(0.43*v.colour*diffuse,1.);
    }
    return vec4f(c,1.);
}

@vertex fn fullscreen(@builtin(vertex_index) i:u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32((i<<1u)&2u),f32(i&2u));
    return vec4f(uv*2.-1.,0.,1.);
}

// Paired depth samples cancel first-order surface slope. Only nearer
// neighbours within a few centimetres contribute to contact darkening.
fn nearer(pt:vec2i,z:f32,scale:f32) -> f32 {
    let q = clamp(pt,vec2i(0),vec2i(camera.viewport.xy)-1);
    let d = (z-textureLoad(depths,q,0))/camera.eye.w;
    return clamp(d/scale,-1.,1.)*(1.-smoothstep(0.012,0.045,abs(d)));
}

// Study compositor profile in output pixels. Coverage is geometry based.
// Blur is purely cosmetic and cannot reveal the replaced region.
const radius = 54;
const feather = 0.65 * f32(radius);

// Orthographic box projection. Each world axis contributes a pair of
// parallel edges. Their maximum signed support distance gives a conservative
// expansion at corners, with the same feather width for any camera angle.
fn edge_distance(pixel: vec2f) -> f32 {
    let center = (camera.guard_high.xyz + camera.guard_low.xyz)*0.5-camera.origin.xyz;
    let half_size = (camera.guard_high.xyz-camera.guard_low.xyz)*0.5;
    let ppm = camera.up.w*camera.viewport.y*0.5;
    let x = camera.right.xyz;
    let y = -camera.up.xyz;
    let offset = pixel-camera.viewport.xy*0.5-ppm*vec2f(dot(center,x), dot(center,y));
    var dist = -1e9;
    for(var i=0;i<3;i++) {
        let perp=vec2f(-y[i],x[i]);
        if dot(perp,perp)>1e-10 {
            let n=normalize(perp);
            let extent=ppm*dot(abs(x*n.x+y*n.y),half_size);
            dist=max(dist,abs(dot(offset,n))-extent);
        }
    }
    return dist;
}

fn backdrop(pixel:vec2f) -> vec3f {
    let uv=pixel/camera.viewport.xy;
    let q=(uv-vec2f(0.5,0.4))*vec2f(1.1,1.);
    let base=mix(vec3f(0.716,0.784,0.761),vec3f(0.93,0.947,0.939),exp(-dot(q,q)*7.));
    // Studio floor guides, in screen space. Keep them outside the model shading.
    let depth=max(0.01,uv.y-0.5);
    let plane=vec2f((uv.x-0.5)*4.,1.8)/depth;
    let width=max(fwidth(plane),vec2f(0.0001));
    let lines=abs(fract(plane+0.5)-0.5)/width;
    let grid=1.-smoothstep(0.12,0.95,min(lines.x,lines.y));
    return base*(1.-smoothstep(0.05,0.44,depth)*(0.04+grid*0.11));
}

// Three standard deviations per side. Integer taps avoid requiring a
// filterable floating point texture or feature-dependent sampler support.
fn convolve(p:vec2i,axis:vec2i,source:texture_2d<f32>) -> vec4f {
    var sum=vec4f(0.);
    var total=0.;
    for(var i=-radius;i<=radius;i++){
        let d=f32(i)/f32(radius);
        let weight=exp(-4.5*d*d);
        let q=clamp(p+i*axis,vec2i(0),vec2i(camera.viewport.xy)-1);
        sum+=weight*textureLoad(source,q,0);
        total+=weight;
    }
    return sum/total;
}

@fragment fn horizontal(@builtin(position) pixel:vec4f) -> @location(0) vec4f {
    // Retain a vertical halo for the following pass.
    if edge_distance(pixel.xy)>2.*f32(radius)+feather {discard;}
    return convolve(vec2i(pixel.xy),vec2i(1,0),resolved);
}

@fragment fn finish(@builtin(position) pixel:vec4f) -> @location(0) vec4f {
    let p=vec2i(pixel.xy);
    let z=textureLoad(depths,p,0);
    let rgba=textureLoad(resolved,p,0);
    let colour=rgba.rgb;
    var c=colour;
    let distance=edge_distance(pixel.xy);
    let ndc=vec2f(pixel.x,camera.viewport.y-pixel.y)*2./camera.viewport.xy-1.;
    let world=camera.origin.xyz+camera.right.xyz*(ndc.x/camera.right.w)
        +camera.up.xyz*(ndc.y/camera.up.w)+camera.eye.xyz*((0.5-z)/camera.eye.w);
    // The box is already opaque in the depth pass. Keep unrelated visible
    // surfaces sharp, even when a forearm crosses its projected silhouette.
    let outside=abs(world-clamp(world,camera.guard_low.xyz,camera.guard_high.xyz));
    // Across the waist and thighs, keep the original feather. On either
    // side, the hands sit beyond the lateral bounds of the replacement.
    let foreground=z<1. && (outside.x>0.002 || (distance < -1. && outside.z>0.002));
    if foreground {
        let mpp=2./(camera.viewport.y*camera.up.w);
        var sum=0.;
        for(var i=0; i<12; i++){
            let a=f32(i)*2.3999632;
            let radius=min(28.,min(0.015/mpp,4.)*f32(i+1)*0.5+1.);
            let offset=vec2i(round(vec2f(cos(a),sin(a))*radius));
            let s=max(radius*mpp,0.0002);
            let pair=nearer(p+offset,z,s)+nearer(p-offset,z,s);
            sum+=clamp(pair-0.04,0.,1.);
        }
        c*=1.-sum*(0.68/12.);
        // Short screen-space visibility estimate toward the key disk. Reject
        // detached foreground geometry and avoid shadows across the guard.
        let toward=unit(vec3f(-2.037,3.275,2.4656)-world);
        let dir=vec2f(dot(toward,camera.right.xyz),-dot(toward,camera.up.xyz));
        let rise=dot(toward,camera.eye.xyz);
        var shadow=0.;
        for(var j=1;j<=14;j++){
            let step_m=max(0.00075,1.5*mpp)*f32(j);
            let pos=clamp(p+vec2i(round(dir*(step_m/mpp))),vec2i(0),vec2i(camera.viewport.xy)-1);
            let dz=(z-textureLoad(depths,pos,0))/camera.eye.w-step_m*rise;
            let bias=0.0003+1.5*mpp+0.24*step_m;
            shadow+=smoothstep(bias,bias*3.7,dz)*(1.-smoothstep(0.025,0.050,dz));
        }
        let occlusion=min(1.,shadow*0.135)*smoothstep(0.1,0.6,rise);
        c*=1.-occlusion*vec3f(0.26,0.27,0.225);
    }
    // The resolve texture is premultiplied. Blend the backdrop into
    // partially covered hair and silhouette pixels, too.
    let bg=backdrop(pixel.xy);
    c+=(1.-rgba.a)*bg;
    if !foreground && distance<f32(radius)+feather {
        let blurred=convolve(p,vec2i(0,1),softened);
        let opacity=1.-smoothstep(f32(radius)-feather,f32(radius)+feather,distance);
        c=mix(c,blurred.rgb+(1.-blurred.a)*bg,opacity);
    }
    // The kernel lies entirely within the projected replacement. Avoid
    // half-float alpha roundoff leaking the light backdrop into its core.
    if !foreground && distance < -f32(radius) { c=privacy_colour; }
    if camera.origin.w > 0.5 {
        c = select(1.055 * pow(c,vec3f(1./2.4))-0.055, c*12.92, c <= vec3f(0.0031308));
    }
    return vec4f(c,1.);
}
