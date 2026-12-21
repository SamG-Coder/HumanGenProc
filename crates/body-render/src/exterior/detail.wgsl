// Exterior material detail in rest metres. The chart is independent of
// lights, view, pose, skin tone and the destination engine's tone mapper.
@group(0) @binding(15) var<storage,read> skin_points: array<vec4f>;
@group(0) @binding(16) var<storage,read_write> skin_texels: array<vec2u>;

fn local_field(p: vec2f, seed: f32) -> f32 {
    let d = fract(p);
    let w = d*d*(3.-2.*d);
    let a = vec3f(floor(p),seed);
    let lo = mix(skin_hash(a).x,skin_hash(a+vec3f(1.,0.,0.)).x,w.x);
    let hi = mix(skin_hash(a+vec3f(0.,1.,0.)).x,skin_hash(a+vec3f(1.,1.,0.)).x,w.x);
    return mix(lo,hi,w.y) - 0.5;
}

fn skin_weight(p: vec3f, st: vec2f) -> f32 {
    let edge = 0.5-max(abs(st.x-0.5),abs(st.y-0.5));
    return smoothstep(0.009,0.043,edge)*smoothstep(-21.,-2.,p.z);
}

// Horizontal compression of the forehead and a tapering crease above
// the lid. Width and relief follow the existing age and complexion dials.
fn skin_creases(p: vec3f,seed: f32) -> f32 {
    let x=abs(p.x);
    let y=p.y;
    let jitter=local_field(p.xy*0.145,seed)*0.63;
    let f=y-1645.8+1.02*cos(0.10*p.x+seed)-0.00185*x*x+0.036*p.x+jitter;
    let furrow=local_field(vec2f(p.x*0.08,y*0.13),seed+9.);
    let weight=(1.-smoothstep(17.,51.,x))*(0.55+0.64*furrow);
    let brow=weight*(skin_fold(f*1.50)
        +0.50*skin_fold((f-8.1-0.85*sin(p.x*0.21))*1.76)
        +0.28*skin_fold((f+9.5+0.73*cos(p.x*0.12))*1.64));
    let u=(x-32.)/16.;
    let eye=(1.-smoothstep(0.64,1.17,abs(u)));
    let lid=eye*skin_fold((y-1606.8+5.9*u*u+0.38*u+0.38*jitter)*1.22);
    let trough=eye*skin_fold((y-1587.5-5.1*u*u-0.41*u+0.65*jitter)*1.11);
    return smoothstep(60.,95.,p.z)*(brow*camera.complexion_detail.w+(2.67*lid+1.06*trough)*camera.sculpt[3].x);
}

// Follow the turning surface. On the sides of a neck or temple,
// fixed XY coordinates would smear pores into horizontal scratches.
fn grain_position(p: vec3f) -> vec2f {
    let a = atan2(p.x,p.z+22.);
    let c = cos(a);
    return vec2f(78.*a + 0.4*p.x*c*c,p.y);
}

fn lip_margin(p: vec3f) -> f32 {
    let x=abs(p.x);
    let dy=p.y-1538.+0.65*cos(x*0.38);
    return (1.-smoothstep(13.,24.,x))*(1.-smoothstep(3.,9.,abs(dy)+0.01*x*x))
        *smoothstep(78.,106.,p.z);
}

// Relief in mm. Distort the small pore cells so the most visible glints
// follow real skin folds instead of sitting on straight rows.
fn micro_surface(p: vec3f, seed: f32) -> vec3f {
    let q = grain_position(p);
    let a = local_field(q*0.81,seed);
    let b = local_field(q*1.07,seed+5.);
    let spot = q*vec2f(1.44,1.25) + vec2f(a,b)*0.69 + seed;
    let rnd = skin_hash(vec3f(floor(spot),seed+2.));
    let d = length(fract(spot)-(0.27+0.46*rnd.xy));
    let pore = (1.-smoothstep(0.02,0.17+0.14*rnd.z,d))*(0.45+0.9*rnd.z);
    let fine = local_field(q*2.34,seed+3.);
    let fine_lines = facial_detail(p,0.18,vec4f(camera.sculpt[3].x,0.,0.,0.),camera.skin.w).x;
    let groove = local_field(vec2f(p.x*1.55 + b*0.40,p.y*0.29),seed+23.);
    let lip = lip_margin(p);
    let height = (0.038*a+0.076*fine-0.119*pore)*camera.sculpt[3].y
        +0.61*fine_lines-0.23*skin_creases(p,seed)+lip*0.18*groove;
    return vec3f(height,pore,fine);
}

// A steep overhang, mouth or eyelid may give two neighbouring texels
// unrelated surfaces. Use a flat slope there, never a silhouette bevel.
fn relief(t: u32, p: vec3f, h: f32, seed: f32) -> f32 {
    let q = skin_points[t].xyz * 1000.;
    let span = distance(p,q);
    if span > 1.25 || span < 0.04 { return 0.; }
    return (micro_surface(q,seed).x-h)/span;
}

fn encode_srgb(c: vec3f) -> vec3f {
    return select(1.055*pow(max(c,vec3f(0.)),vec3f(1./2.4))-0.055,12.92*c,c<=vec3f(0.0031308));
}

@compute @workgroup_size(8,8)
fn detail_map(@builtin(global_invocation_id) id: vec3u, @builtin(num_workgroups) groups: vec3u) {
    let n = 8u*groups.x;
    let t = id.x+n*id.y;
    if id.y>=n+n/4u {
        skin_texels[t]=body_map(id.xy,t,n);
        return;
    }
    if id.y>=n {
        let side = id.x/(n/2u);
        let pos = vec2u(id.x%(n/2u),id.y-n);
        let st = (vec2f(pos)+0.5)/vec2f(f32(n/2u),f32(n/4u));
        skin_texels[t]=eye_detail(st,f32(side));
        return;
    }
    let source = skin_points[t];
    let p = source.xyz*1000.;
    let weight = skin_weight(p,(vec2f(id.xy)+0.5)/f32(n));
    var pigment = vec3f(1.);
    var slope = vec2f(0.);
    var rough = select(0.47,source.w,source.w>0.);
    if weight>0. {
        let seed = 7.+floor(camera.skin.w*1024.);
        var v: Vertex;
        v.material=1u;
        v.colour=vec3f(1.);
        v.rest=source.xyz;
        let detail = complexion(v,0.00019)/max(complexion(v,0.0022),vec3f(0.001));
        let micro = micro_surface(p,seed);
        let dx = relief(t+1u,p,micro.x,seed)-relief(t-1u,p,micro.x,seed);
        let dy = relief(t+n,p,micro.x,seed)-relief(t-n,p,micro.x,seed);
        slope = -weight*0.5*vec2f(dx,dy);
        let field = grain_position(p)+p.z*vec2f(-0.13,0.06);
        let blotch = local_field(field*0.21,seed+17.);
        let fleck = local_field(field*0.68,seed+11.);
        let mottle = (0.16*blotch+0.37*fleck+0.74*micro.z)*camera.sculpt[3].z;
        let x = abs(p.x);
        let nose = (1.-smoothstep(9.,21.,x))*smoothstep(108.,127.,p.z);
        let cheeks = (vec2f(x,p.y)-vec2f(40.,1575.))/vec2f(30.,22.);
        let flush = max(nose,exp2(-dot(cheeks,cheeks)))*camera.complexion_detail.y;
        let sheen = max(nose,smoothstep(1615.,1649.,p.y)*(1.-smoothstep(24.,61.,x)));
        // A portion of the painted socket occlusion is already present in
        // the path traced light. Keep the vascular hue in the under-eye.
        let u = (x-32.)/18.;
        let under = p.y-1585.-6.*u*u;
        let socket = exp2(-0.029*under*under)*(1.-smoothstep(0.55,1.23,abs(u)));
        let lip = lip_margin(p);
        let red = (vec2f(x,p.y)-vec2f(8.,1561.))/vec2f(11.,12.);
        let alar = exp2(-dot(red,red))*smoothstep(90.,108.,p.z);
        let tone = mottle*vec3f(0.65,0.86,0.92)+flush*vec3f(0.15,-0.32,-0.21)
            + alar*vec3f(0.09,-0.17,-0.12)+lip*vec3f(-0.04,-0.16,-0.08)
            + camera.sculpt[3].w*socket*vec3f(0.27,0.32,0.21)
            - vec3f(0.86*skin_creases(p,seed))
            - vec3f(0.84*micro.y*camera.sculpt[3].y);
        let face = smoothstep(29.,76.,p.z);
        pigment=mix(pigment,pow(detail,vec3f(mix(0.38,0.96,face)))*exp2(tone),weight);
        rough=clamp(rough+weight*(0.17*fleck+0.16*micro.z+0.11*micro.y-0.093*sheen-0.08*lip),0.27,0.72);
    }
    let normal = normalize(vec3f(slope,1.));
    skin_texels[t] = vec2u(pack4x8unorm(vec4f(encode_srgb(0.5*pigment),rough)),
                           pack4x8unorm(vec4f(0.5+0.5*normal,1.)));
}
