// Rest-space pigments stay fixed to the original surface during shape edits,
// head rotations and gait. The reference settings leave sampled colours intact.
fn strand_colour(v: Vertex) -> vec3f {
    if camera.hair.w == 0. { return v.colour; }
    let intensity = dot(v.colour,vec3f(0.213,0.715,0.072));
    let variation = clamp(0.55+5.6*intensity,0.6,1.55);
    let tip = mix(0.84,1.12,v.params.b);
    return mix(v.colour,camera.hair.rgb*variation*tip,camera.hair.w);
}

fn skin_hash(p: vec3f) -> vec3f {
    var q = fract(p * vec3f(0.1031,0.1030,0.0973));
    q += dot(q,q.yxz + 33.33);
    return fract((q.xxy+q.yxx)*q.zyx);
}

// A signed light/dark pair suggests a shallow fold in albedo. Neither this
// nor the pore field changes the mesh. Distances are in rest-frame mm.
fn skin_fold(distance: f32) -> f32 {
    let rim = distance - 1.65;
    return exp2(-distance*distance) - 0.33*exp2(-rim*rim);
}

fn facial_detail(p: vec3f, pixel: f32, weights: vec4f, seed: f32) -> vec3f {
    let x = abs(p.x);
    let y = p.y;
    let face = smoothstep(43.,88.,p.z)*smoothstep(1475.,1505.,y)
        *(1.-smoothstep(1660.,1700.,y));
    let fine = 1.-smoothstep(0.45,1.75,pixel);
    let cheek = (vec2f(x,y)-vec2f(43.,1572.))/vec2f(26.,22.);
    let flush = exp2(-dot(cheek,cheek));
    var tone = vec3f(0.);

    if weights.w>0. || weights.x>0. {
        let u = (x-32.)/18.;
        let under = y-1585.-6.*u*u;
        let socket = 1.-smoothstep(0.55,1.23,abs(u));
        let shade = socket*exp2(-0.029*under*under);
        tone -= weights.w*shade*vec3f(0.46,0.52,0.32);
        if weights.x>0. && fine>0. {
            // Taper the furrow between the nose and mouth, and the shallow
            // lower lid arc. Use the same seed on both sides with small drift.
            let drift = 0.4*sin(p.x*0.35+y*0.34+seed*31.);
            let t = (1556.-y)/29.;
            let crease = x-16.-t*(24.-12.*t)+drift;
            let fold = skin_fold(crease*0.71)*smoothstep(-0.1,0.22,t)
                *(1.-smoothstep(0.64,1.1,t));
            let lid = socket*skin_fold((under+2.6+drift)*1.25);
            let temple = x-47.;
            let rays = vec2f(y-1597.+drift)+vec2f(0.16,0.56)*temple;
            let corner = smoothstep(0.,5.,temple)*(1.-smoothstep(7.,17.,temple))
                *(skin_fold(rays.x*1.6)+0.7*skin_fold(rays.y*1.5));
            tone -= weights.x*fine*vec3f(0.29*fold+0.26*lid+0.21*corner);
        }
    }
    if weights.z>0. && pixel<3. {
        // Low-frequency colour variation, continuous across cell boundaries.
        let q = p.xy*0.13+p.z*vec2f(0.04,-0.06)+seed*59.;
        let f = smoothstep(vec2f(0.),vec2f(1.),fract(q));
        let cell = vec3f(floor(q),2.);
        let a = mix(skin_hash(cell).x,skin_hash(cell+vec3f(1.,0.,0.)).x,f.x);
        let b = mix(skin_hash(cell+vec3f(0.,1.,0.)).x,skin_hash(cell+vec3f(1.,1.,0.)).x,f.x);
        let mottling = (mix(a,b,f.y)-0.5)*(1.-smoothstep(1.,3.,pixel));
        tone += weights.z*(0.42+flush)*mottling*vec3f(0.17,0.31,0.37);
    }
    if weights.y>0. && pixel<0.65 {
        let q = p/0.84+seed*127.;
        let centre = 0.31+0.38*skin_hash(floor(q));
        let d = length(fract(q)-centre);
        let pore = skin_fold(d*9.)*(1.-smoothstep(0.21,0.31,d));
        let zone = max(flush,smoothstep(114.,134.,p.z));
        tone -= vec3f(weights.y*(0.07+0.18*zone)*pore*(1.-smoothstep(0.17,0.65,pixel)));
    }
    return tone*face;
}

fn complexion(v: Vertex, pixel: f32) -> vec3f {
    let controls = camera.skin;
    let pigment = camera.complexion_detail;
    let detail = camera.sculpt[3];
    if all(controls.xyz==vec3f(0.)) && all(pigment==vec4f(0.)) && all(detail==vec4f(0.)) { return v.colour; }
    let tint = vec3f(0.10,-0.04,-0.19)*controls.y;
    var c = v.colour * exp2(controls.x*vec3f(0.52,0.70,0.85)+tint);
    if controls.z>0. && pixel<0.002 {
        // One bounded spot per cell. Keep centres at least a radius from
        // the edges so the sphere field never breaks at a cell boundary.
        let point = (v.rest + controls.w) / 0.0042;
        let cell = floor(point);
        let rnd = skin_hash(cell);
        let centre = 0.28 + 0.44*rnd;
        let d = length(fract(point)-centre);
        let chance = skin_hash(cell+19.);
        let radius = 0.09 + 0.17*chance.x;
        let spread = clamp(pixel/0.006,0.037,0.21);
        let spot = 1.-smoothstep(radius-spread,radius+spread,d);
        let face = smoothstep(1.51,1.56,v.rest.y)*(1.-smoothstep(1.59,1.65,v.rest.y));
        let weight = mix(0.23,0.9,face*smoothstep(0.045,0.086,v.rest.z));
        let amount = smoothstep(chance.y,chance.y+0.08,controls.z*weight);
        c *= 1.-vec3f(0.27,0.41,0.47)*spot*amount*(1.-smoothstep(0.0007,0.002,pixel));
    }
    // Registered to the undistorted lip seam and alae in the rest scan.
    // Apply pigment before lighting, fading fine lines with pixel footprint.
    if v.rest.y>1.46 && v.rest.z>0.055 && any(pigment>vec4f(0.)) {
        let p = v.rest*1000.;
        let x = abs(p.x);
        let anterior = smoothstep(55.,96.,p.z);
        let fine = 1.-smoothstep(0.00045,0.002,pixel);
        let dy = p.y-1538.+0.65*cos(x*0.38);
        let width = 1.-smoothstep(13.,24.,x);
        let lip = width*(1.-smoothstep(3.,9.,abs(dy)+0.01*x*x));
        let cheek = (vec2f(x,p.y)-vec2f(44.,1573.))/vec2f(23.,20.);
        let ala = (vec2f(x,p.y)-vec2f(10.,1556.))/vec2f(5.,2.3);
        let folds = width*exp(-dy*dy*0.7)+exp(-dot(ala,ala));
        let line = p.y-1648.+1.3*cos(x*0.123)+0.12*p.x;
        let fold = sin(line*0.41);
        let brow = (1.-smoothstep(2.,17.,abs(line)))*(1.-smoothstep(24.,53.,x));
        c *= exp2(anterior*(pigment.x*lip*vec3f(0.03,-0.67,-0.44)
            + pigment.y*exp(-dot(cheek,cheek))*vec3f(0.14,-0.22,-0.18)
            - vec3f(fine*(pigment.z*folds*1.55+pigment.w*brow*exp(-fold*fold*9.)*0.23))));
    }
    if v.rest.y>1.475 && v.rest.y<1.7 && v.rest.z>0.043 && any(detail>vec4f(0.)) {
        c *= exp2(facial_detail(v.rest*1000.,pixel*1000.,detail,controls.w));
    }
    return c;
}

fn iris_colour(v: Vertex, pixel: f32) -> vec3f {
    if v.material!=3u || camera.iris.w==0. { return v.colour; }
    let q = (vec2f(abs(v.rest.x),v.rest.y)-vec2f(0.0328,1.5977))/0.0055;
    let r = length(q);
    let angle = atan2(q.y, q.x);
    let ray = sin(39.*angle+2.8*r)*sin(63.*angle-r*3.);
    let fleck = 0.16*ray*(1.-smoothstep(0.00008,0.00046,pixel));
    let rim = 1.-0.57*smoothstep(0.78,1.0,r);
    let core = (1.-smoothstep(0.40,0.70,r))*vec3f(0.045,0.018,0.005);
    let pigment = camera.iris.rgb*(1.+fleck)*rim + core;
    return mix(v.colour,pigment,camera.iris.w);
}

// Kinds are registered at the source rest surface. Use exactly the same
// lips, keratin plate, nail fold and cavity pigments in native exports.
fn skin_albedo(v: Vertex, footprint: f32) -> vec3f {
    let nail=smoothstep(0.24,0.88,v.fibre.y);
    var albedo = complexion(v,footprint);
    // The perionyx is a separate donor region. Retain the skin tone at
    // its outer edge and shade the shallow fold at the plate boundary.
    let fold=smoothstep(0.,0.24,v.fibre.y)*(1.-smoothstep(0.24,0.52,v.fibre.y));
    let plate=albedo*vec3f(1.12,1.02,1.10)+vec3f(0.054,0.032,0.036);
    albedo = mix(albedo*(1.-0.15*fold),plate,nail);
    if v.fibre.y<0. {
        let depth=saturate(-v.fibre.y);
        let shadow=mix(vec3f(0.24,0.046,0.038),vec3f(0.011,0.0018,0.0012),smoothstep(0.,0.78,depth));
        albedo=mix(albedo,shadow,smoothstep(0.,0.15,depth));
    }
    return albedo;
}

fn iris_albedo(v: Vertex, footprint: f32) -> vec3f {
    return 0.43*iris_colour(v,footprint);
}
