struct Scene {
    right: vec4f,
    up: vec4f,
    eye: vec4f,
    origin: vec4f,
    viewport: vec4f,
    guard_low: vec4f,
    guard_high: vec4f,
    shape: vec4f,
    features: vec4f,
    style: vec4f,
    skin: vec4f,
    iris: vec4f,
    hair: vec4f,
    motion: vec4f,
    bones: array<vec4f, 40>,
    regions: array<vec4f, 8>,
    stature: vec4f,
    composition: vec4f,
    proportion: vec4f,
    complexion_detail: vec4f,
    contours: vec4f,
    sculpt: array<vec4f,4>,
    jaw_rotation: vec4f,
    jaw_travel: vec4f,
}
@group(0) @binding(0) var<uniform> camera: Scene;
@group(0) @binding(1) var resolved: texture_2d<f32>;

@group(0) @binding(10) var groom: texture_2d<f32>;
@group(0) @binding(2) var depths: texture_depth_multisampled_2d;

// Rest-space soft-tissue estimate. See docs/composition-preview.md for the
// captured section bounds and radial fat slopes. The reference exits exactly.
// Displacement is shared by skin, fibre roots, T02 and garment rest anchors.
// T04 receives only area gain, leaving the skeleton and joint centres alone.
// The reference hand starts above 645 mm. Use the same depth-dependent
// gap as the rig for height and composition so the thumb never borrows
// the torso transform. See docs/arm-boundary.md.
fn arm_membership(rest:vec3f)->f32 {
    if rest.y<0.64 || rest.y>=1.47 { return 0.; }
    return arm_weight(rest);
}

fn composition_point(position: vec3f, muscle: bool) -> vec3f {
    return tissue_point(position,muscle,true);
}

fn tissue_point(position:vec3f,muscle:bool,garment:bool)->vec3f {
    let c = camera.composition.xy;
    if !any(c > vec2f(0.)) || position.y <= 0.12 || position.y >= 1.49 { return position; }
    let p = position*1000.;
    let y = p.y;
    let x = abs(p.x);
    let lean = select(c.x,0.,muscle);
    let hip = smoothstep(710.,935.,y);
    let thigh = portrait_band(y,470.,640.,745.,930.).x;
    let calf = portrait_band(y,120.,290.,350.,470.).x;
    let chest = portrait_band(y,1090.,1250.,1360.,1490.).x;
    let trunk = portrait_band(y,710.,925.,1075.,1490.).x;
    let axis = mix(vec2f(mix(94.,84.,smoothstep(350.,520.,y)),
                          mix(-15.,10.,smoothstep(350.,500.,y))),vec2f(0.),hip);
    let radial = vec2f(x,p.z) - axis;
    // Scale a section relative to its measured radius. Dampen the field at
    // the medial seam so neighbouring legs cannot move through one another.
    let gain = c.y*(calf+thigh+0.55*chest+0.15*trunk);
    let loss = lean*(0.32*calf+0.56*thigh+1.70*trunk+0.32*chest);
    let radius = mix(mix(58.,72.,smoothstep(450.,600.,y)),145.,hip);
    var shift = radial * (gain-loss/radius);
    shift.x *= smoothstep(0.,55.,x);
    // Blend over a wider interval at the shoulder where deltoid and chest
    // meet. A hard switch here folds the lateral chest at maximum gain.
    let shoulder = smoothstep(1120.,1250.,y);
    var arm = mix(smoothstep(153.,171.,x),smoothstep(130.,201.,x),shoulder);
    // Keep panels on the pelvic field. Only the separated
    // lower arm needs the depth-aware boundary.
    if garment { arm=0.; } else if y<1205. {
        arm=mix(arm_membership(position),arm,smoothstep(1110.,1205.,y));
    }
    let upper = portrait_band(y,1110.,1240.,1375.,1490.).x;
    let fore = portrait_band(y,870.,995.,1025.,1110.).x;
    let arm_axis = vec2f(225.-0.086*(y-1000.),mix(-9.,-20.,smoothstep(1000.,1350.,y)));
    let arm_radial = vec2f(x,p.z)-arm_axis;
    let arm_scale = c.y*(upper+fore)-lean*(0.70*upper/51.+0.27*fore/38.);
    let limb = arm_radial*arm_scale;
    shift = mix(shift,limb,arm);
    return position + 0.001*vec3f(sign(p.x)*shift.x,0.,shift.y);
}

struct Vertex {
    @builtin(position) clip: vec4f,
    // At a sub-pixel triangle the pixel centre can fall well outside
    // the face. Sample the material at a covered location so interpolation
    // cannot extrapolate colour or roughness to a negative value.
    @location(0) @interpolate(perspective, centroid) world: vec3f,
    @location(1) @interpolate(perspective, centroid) normal: vec3f,
    @location(2) @interpolate(perspective, centroid) colour: vec3f,
    @location(3) @interpolate(perspective, centroid) params: vec4f,
    @location(4) @interpolate(flat) material: u32,
    @location(5) @interpolate(linear, centroid) fibre: vec2f,
    @location(6) @interpolate(perspective, centroid) rest: vec3f,
}

fn unit(n:vec3f) -> vec3f {
    return n * inverseSqrt(max(dot(n,n),1e-12));
}

// Integrated trapezoid. Translation and vertical derivative are continuous
// through each joint. The centre of the shaft takes a constant strain.
fn stature_ramp(y:f32, a:f32, b:f32) -> vec2f {
    let t=clamp((y-a)/(b-a),0.,1.);
    let u=min(t,1.-t);
    let f=select(u-0.05,5.*u*u,u<0.1)/0.9;
    return vec2f(select(f,1.-f,t>0.5),min(10.*u,1.)/(0.9*(b-a)));
}
fn stature_vertex(v:PosedVertex, rest:vec3f, material:u32)->PosedVertex {
    let d=camera.stature;
    let y=v.position.y;
    var shift=d.x*stature_ramp(y,0.060,0.478)
        +(d.y-d.x)*stature_ramp(y,0.480,0.905)
        +(d.z-d.y)*stature_ramp(y,0.907,1.409)
        +(d.w-d.z)*stature_ramp(y,1.409,1.490);
    // Classify by bind position so a passing hand never becomes thigh.
    // Shoulder to elbow 65 mm and shoulder to grip 110 mm per 230 mm
    // of stature spread. Translate the whole hand below the wrist.
    var arm=smoothstep(0.149,0.174,abs(rest.x));
    if material==10u { arm=0.; } else if rest.y<1.205 {
        arm=mix(arm_membership(rest),arm,smoothstep(1.110,1.205,rest.y));
    }
    if arm>0. && y<1.409 {
        let reach=vec2f(d.z,0.)-d.w/230.*(
            65.*stature_ramp(-y,-1.409,-1.111)+45.*stature_ramp(-y,-1.111,-0.854))*vec2f(1.,-1.);
        shift=mix(shift,reach,arm);
    }
    return PosedVertex(v.position+vec3f(0.,shift.x,0.),
        unit(v.normal/vec3f(1.,1.+shift.y,1.)));
}

@vertex fn vs(@builtin(vertex_index) vertex_id: u32, @builtin(instance_index) binding_id: u32,
              @location(0) position: vec3f, @location(1) normal: vec4f,
              @location(2) colour: vec4f, @location(3) params: vec4f) -> Vertex {
    let view = mat3x3f(camera.right.xyz, camera.up.xyz, camera.eye.xyz);
    var out: Vertex;
    out.rest = position;
    out.material = u32(round(colour.w * 255.));
    // Negative skin tags are the only vertices outside the pinned walk
    // permutation. Other materials use normal.w for unrelated fields.
    let refined = (out.material == 1u || out.material == 8u) && normal.w < 0.;
    let tag = u32(max(0.,round(-normal.w*127.)-1.));
    let region = (tag >> 2u) & 15u;
    var shaped = portrait(position, normal.xyz, out.material, camera.shape, camera.features);
    if camera.viewport.z > 0. && !(camera.motion.x == 2. && binding_id == 2u) {
        shaped = thigh_fit(shaped.position,shaped.normal,out.material);
    }
    let muscle = (binding_id & 0x30000000u) != 0u;
    if muscle || out.material == 1u || out.material == 7u || out.material == 8u || out.material == 10u {
        shaped.position = tissue_point(shaped.position,muscle,out.material==10u);
    }
    if camera.motion.z>0. && (position.y>1.385 || (out.material==7u && params.g<0.99)) {
        let low = select(params.b, params.r, refined || out.material==8u);
        let skin_weight = (params.g*256. + low) / 257.;
        let influence = select(params.g,skin_weight,out.material==1u || out.material==8u);
        let lingual=muscle && params.b>0.;
        shaped=jaw_vertex(shaped,position,out.material,binding_id,influence,lingual);
    }
    var posed: PosedVertex;
    if camera.motion.x == 2. && binding_id == 2u {
        let panel = fitted_cloth[vertex_id];
        posed = PosedVertex(panel.position.xyz,panel.normal.xyz);
    } else if camera.motion.x == 2. && refined {
        let id = u32(round(params.b*255.)) | (u32(round(params.a*255.)) << 8u) | ((tag&3u) << 16u);
        posed = apply_recorded(shaped.position,shaped.normal,attachment_pose(3u*id));
    } else if camera.motion.x == 2. && binding_id == 4u {
        let id = u32(round(params.b*255.)) | (u32(round(params.a*255.)) << 8u)
            | ((u32(round(normal.w*127.)) & 3u) << 16u);
        posed = apply_recorded(shaped.position, shaped.normal, deformations[id]);
    } else if camera.motion.x == 2. {
        posed = recorded_vertex(shaped.position, shaped.normal, binding_id & 0xedffffffu, vertex_id);
    } else {
        posed = pose_vertex(shaped.position, shaped.normal, out.material, select(0.,normal.w,out.material == 10u));
    }
    if camera.stature.w != 0. { posed = stature_vertex(posed, position,out.material); }
    let p = (posed.position - camera.origin.xyz) * view;
    out.normal = posed.normal * view;
    out.colour = colour.rgb;
    out.params = params;
    if out.material == 10u {
        // Unpack the high precision panel coordinate before interpolation.
        let packed = u32(round(params.g*255.));
        out.params.g = f32(packed >> 4u)/15.;
        out.params.b = (round(params.b*255.)*16. + f32(packed & 15u))/4095.;
    }
    if camera.motion.z>0. && (binding_id & 0x08000000u)!=0u {
        // Attenuate studio illumination behind the lips.
        out.colour*=mix(vec3f(0.22,0.15,0.115),vec3f(1.),camera.motion.w);
    } else if camera.motion.z>0. && camera.motion.w==0. && (binding_id & 0x32000000u)!=0u {
        // In the assembled view the teeth and lips occlude the studio
        // lights. Retain full illumination in isolated tissue views.
        let cavity = (1.-smoothstep(0.016,0.032,abs(position.x))) *
            (1.-smoothstep(0.014,0.032,abs(position.y-1.535))) *
            (1.-smoothstep(0.100,0.119,position.z));
        out.colour*=mix(vec3f(1.),vec3f(0.14,0.078,0.065),cavity);
    }
    if out.material==7u && params.g<0.99 {out.params.g=1.;}
    if out.material==8u {out.params.r=97./255.;out.params.g=1.;}
    if out.material == 1u {
        out.params.g=1.;
        out.fibre.x = select(normal.w,select(0.,1.,tag>=64u),refined);
        if refined {
            if position.y>1.46 {out.params.r=125./255.;}
            // Interpolate keratin coverage at the registered nail perimeter.
            out.fibre.y = select(0.,1.,region==7u);
            if region==8u {out.fibre.y=0.26;}
            if region==3u || region==4u {out.fibre.y=-1.;}
        }
    }
    out.world = posed.position;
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
    let garment_pixel = fwidth(v.params.ba);
    let footprint = length(fwidth(v.rest));
    // Original tissue boxes are only fitting landmarks. Never shade their
    // surfaces or the interior of the protected volume under the underwear.
    if v.material == 0u || v.material == 9u { discard; }
    let arm = v.material == 1u && v.fibre.x > 0.999;
    if !arm && v.material != 10u && camera.guard_high.y>0. &&
        v.rest.y>camera.guard_low.y+0.015 && v.rest.y<camera.guard_high.y-0.015 &&
        all(v.rest.xz>=camera.guard_low.xz) && all(v.rest.xz<=camera.guard_high.xz) { discard; }
    let n = unit(v.normal);
    let normal = select(-n,n,n.z >= 0.);
    let basis=mat3x3f(camera.right.xyz,camera.up.xyz,camera.eye.xyz);
    let light = unit((vec3f(-2.037,3.275,2.4656)-v.world)*basis);
    let h = normalize(light+vec3f(0.,0.,1.));
    let edge = pow(max(0.,1.-normal.z),4.);
    let nail=smoothstep(0.24,0.88,v.fibre.y);
    var rough = clamp(v.params.r,0.08,1.);
    if v.material == 1u {rough=mix(rough,0.32,nail);}
    if v.material == 10u {
        var cloth = v;
        cloth.fibre = garment_pixel;
        return knit(cloth, normal, light, camera.style);
    }
    if v.material == 7u {
        let tangent_h = dot(n,h);
        let glint = pow(max(0.,1.-tangent_h*tangent_h),mix(48.,6.,rough));
        let shade = 0.62+0.38*sqrt(max(0.,1.-v.fibre.x*v.fibre.x));
        let floorAlpha = select(0.,0.36*(1.-0.78*smoothstep(0.63,1.,v.params.b)),v.params.g < 0.998);
        let coverage = clamp(v.fibre.y*1.58,floorAlpha,1.) * (1.-smoothstep(0.76,1.20,abs(v.fibre.x)));
        // Portrait scalp samples represent two subpixel strands. Compose
        // their transmittance without expanding the visible silhouette.
        let through = 1.-coverage;
        let alpha = select(coverage,1.-through*through,v.params.g < 0.994);
        return vec4f((strand_colour(v) + 0.047*glint)*shade,alpha);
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
    var albedo = v.colour;
    if skin {
        albedo = complexion(v,footprint);
        // The perionyx is a separate donor region. Retain the skin tone at
        // its outer edge and shade the shallow fold at the plate boundary.
        let fold=smoothstep(0.,0.24,v.fibre.y)*(1.-smoothstep(0.24,0.52,v.fibre.y));
        let plate=albedo*vec3f(1.12,1.02,1.10)+vec3f(0.054,0.032,0.036);
        albedo = mix(albedo*(1.-0.15*fold),plate,nail);
        if v.fibre.y<0. {
            let depth=saturate(-v.fibre.y);
            let shadow=mix(vec3f(0.24,0.046,0.038),vec3f(0.011,0.0018,0.0012),smoothstep(0.,0.78,depth));
            albedo=mix(albedo,shadow,smoothstep(0.,0.15,depth));
            gloss*=1.-depth;
        }
    }
    let surface = albedo*diffuse*v.params.g + gloss;
    // The calibrated linear-light response compresses the red shoulder.
    // Stronger cool fill survives at grazing angles.
    let c = select(surface,surface*vec3f(1.005,1.025,1.07) /
        (1.+surface*vec3f(0.26,0.12,0.10)), skin);
    if v.material==3u || v.material==6u {
        return vec4f(0.43*iris_colour(v,footprint)*diffuse,1.);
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

@fragment fn finish(@builtin(position) pixel:vec4f) -> @location(0) vec4f {
    let p=vec2i(pixel.xy);
    let z=textureLoad(depths,p,0);
    let rgba=textureLoad(resolved,p,0);
    let colour=rgba.rgb;
    var c=colour;

    let ndc=vec2f(pixel.x,camera.viewport.y-pixel.y)*2./camera.viewport.xy-1.;
    let world=camera.origin.xyz+camera.right.xyz*(ndc.x/camera.right.w)
        +camera.up.xyz*(ndc.y/camera.up.w)+camera.eye.xyz*((0.5-z)/camera.eye.w);
    if z<1. {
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
    // Only body depth participated in the contact pass. Both resolves are premultiplied.
    let strands=textureLoad(groom,p,0);
    c=strands.rgb+(1.-strands.a)*c;
    if camera.origin.w > 0.5 {
        c = select(1.055 * pow(c,vec3f(1./2.4))-0.055, c*12.92, c <= vec3f(0.0031308));
    }
    return vec4f(c,1.);
}
