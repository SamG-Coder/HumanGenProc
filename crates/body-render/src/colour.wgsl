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

fn complexion(v: Vertex, pixel: f32) -> vec3f {
    let controls = camera.skin;
    let pigment = camera.complexion_detail;
    if all(controls.xyz==vec3f(0.)) && all(pigment==vec4f(0.)) { return v.colour; }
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
