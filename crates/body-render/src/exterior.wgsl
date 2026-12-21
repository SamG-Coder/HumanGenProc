// Capture the same rest vertex used by the viewport, before projection.
// Preserve signed, physical guide widths instead of a camera-facing expansion.
struct RestVertex {
    position_kind: vec4f,
    normal_coefficient: vec4f,
    albedo_roughness: vec4f,
}
@group(0) @binding(13) var<storage, read> page_words: array<u32>;
@group(0) @binding(14) var<storage, read_write> exterior: array<RestVertex>;

@compute @workgroup_size(128)
fn snapshot(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x;
    if i >= arrayLength(&exterior) { return; }
    let base = i*6u;
    let p = bitcast<vec3f>(vec3u(page_words[base],page_words[base+1u],page_words[base+2u]));
    let n = unpack4x8snorm(page_words[base+3u]);
    let c = unpack4x8unorm(page_words[base+4u]);
    let s = unpack4x8unorm(page_words[base+5u]);
    let v = studio_vertex(i,0u,p,n,c,s);
    if protected_point(v) {
        exterior[i] = RestVertex();
        return;
    }
    var albedo = v.colour;
    var rough = clamp(v.params.r,0.08,1.);
    var coefficient = 0.;
    var normal = v.normal;
    // Keep the base pigment at vertices. Evaluate smaller structures in
    // detail_map so the source tessellation does not set their resolution.
    let pixel = 0.0002;
    if v.material == 1u {
        albedo = skin_albedo(v,0.0022);
        coefficient = v.fibre.y;
        if v.fibre.y>0. {albedo=complexion(v,0.0022);}
        // The viewport uses a wrapped, coloured light rig. Export the
        // diffuse response separately from its surface reflection.
        albedo *= vec3f(0.834,0.681,0.655);
        rough = mix(0.20+rough*0.58,0.32,smoothstep(0.24,0.88,v.fibre.y));
        let mm = v.rest*1000.;
        let temple = smoothstep(65.,79.,abs(mm.x))*(1.-smoothstep(18.,42.,mm.z));
        let ear = temple*smoothstep(1520.,1547.,mm.y)*(1.-smoothstep(1602.,1629.,mm.y));
        albedo *= exp2(ear*vec3f(0.07,-0.30,-0.23));
        rough = mix(rough,0.385,ear);
        if mm.y < 1500. {
            let tissue=flesh(mm);
            let fade=1.-smoothstep(1420.,1500.,mm.y);
            albedo*=mix(vec3f(1.),tissue.rgb,fade);
            rough+=tissue.w*fade;
        }
    }
    if v.material == 2u {
        // The positive side of the rear corneal boundary faces fluid.
        coefficient = select(1.,1.336,v.normal.z < -0.5);
    }
    if v.material >= 3u && v.material <= 5u {
        albedo = vec3f(1.);
        if v.material == 4u {
            // Soften the colour discontinuity at the exposed scleral rim.
            albedo *= 1.33;
        }
        if v.material == 5u {
            coefficient = v.params.a;
            albedo *= 0.92+0.14*coefficient;
        }
    }
    if v.material == 6u { albedo = iris_albedo(v,pixel); }
    if v.material == 255u {
        // The T11 tear meniscus curves up from the lid to the globe.
        // Studio pages visit the first two rings together, then the
        // remaining eleven. Bend only the coating normal at that contact.
        let j = i%(13u*252u);
        let first = select(j%2u,j/2u,j<4u);
        let ring = f32(select(first,j/252u,j>=504u));
        let film = smoothstep(6.5,11.8,ring);
        let lid = smoothstep(0.31,0.8,abs(normal.y));
        let wet = film*lid;
        let lift = select(-0.17,0.29,normal.y>0.);
        normal = normalize(mix(normal,vec3f(normal.x,lift,1.),wet));
        albedo *= mix(vec3f(0.84,0.71,0.80),vec3f(0.63,0.56,0.63),film);
        rough = mix(0.29,0.094,wet);
    }
    if v.material == 7u {
        // Recover the stable per-guide melanin sample encoded by fibres.rs.
        // Restore variation lost to the viewport dye at grazing angles.
        let sample = clamp((s.r/0.37-1.)/0.22,-1.,1.);
        let sun = smoothstep(0.61,1.,-sample);
        let tip = smoothstep(0.15,1.,s.b);
        albedo = strand_colour(v)*exp2(-sample*vec3f(0.94,1.15,1.34));
        albedo *= mix(0.97,1.82,tip);
        albedo += sun*sun*(0.27+0.73*tip)*vec3f(0.33,0.236,0.15);
        coefficient = sign(n.w)*(round(abs(n.w)*127.)-1. + s.w)*(0.00025/126.);
        // The optional scalp batch marks its guides in the spare green
        // byte. Allow finer fibres and exposed ends to transmit more of
        // the underlying warm colour. Preserve all radii and centrelines.
        if s.g<1. {
            let fine = 1.-smoothstep(0.044,0.094,abs(coefficient)*1000.);
            let emergence = 1.-smoothstep(0.01,0.35,s.b);
            let shift = local_field(v.rest.xy*0.34e3+v.rest.z*91.,camera.skin.w*317.);
            let light = smoothstep(-0.18,0.9,0.25-0.85*sample+0.5*shift);
            albedo += vec3f(0.265,0.139,0.092)*light*(0.19+0.75*fine+0.63*emergence);
            rough += 0.053*fine;
        }
    }
    if v.material == 10u { albedo = pow(camera.style.yzw,vec3f(2.2)); }
    var world=v.world;
    if v.material==1u || v.material==7u || v.material==10u {
        let shaped=contour(v,normal);
        world=shaped.position;
        normal=shaped.normal;
    }
    exterior[i] = RestVertex(vec4f(world,f32(v.material)), vec4f(normal,coefficient),
                             vec4f(albedo,rough));
}
