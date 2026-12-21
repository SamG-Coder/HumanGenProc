// The iris, conjunctiva and narrow exposed rim of sclera all sample one
// chart on each side. In the registered plane each 512 x 256 tile spans
// 32 x 16 mm. Keep the real aperture and the separate corneal shell.
fn eye_detail(st: vec2f, side: f32) -> vec2u {
    let p = (st-0.5)*vec2f(32.,16.);
    let q = p/5.5;
    let r = max(length(q),0.0001);
    let seed = 11.+floor(camera.skin.w*1024.)+side*37.;
    let spoke = q/r;
    let radial = spoke*(52.+2.4*local_field(q*6.,seed));
    let fibre = local_field(radial+q*4.,seed+1.);
    let strand = local_field(2.*radial+spoke*13.*r,seed+2.);
    let fleck = local_field(p*2.,seed+7.);
    let ridge = smoothstep(0.08,0.36,fibre+0.4*strand);
    let collerette = r+0.094*local_field(17.*spoke,seed+4.);
    var vertex: Vertex;
    vertex.material = 3u;
    vertex.rest = vec3f(p*0.001+vec2f(0.0328,1.5977),0.1);
    vertex.colour = vec3f(0.071,0.144,0.132);
    let iris = iris_albedo(vertex,0.0000625);
    let amber = 1.-smoothstep(0.37,0.61,collerette);
    let corona = mix(vec3f(1.085,0.95,0.93),vec3f(1.36,0.72,0.44),amber);
    let sunburst = exp2(0.98*fibre+1.15*strand+0.42*fleck);
    let ring = smoothstep(0.76,0.99,r+0.023*fleck);
    let pigment = 1.21*iris*corona*sunburst+iris*ridge*0.34;
    let edge = vec3f(0.096,0.078,0.048);
    let pupil = smoothstep(0.256,0.323,r+fleck*0.017);
    let inside = mix(vec3f(0.0012,0.0007,0.0004),mix(pigment,edge,ring),pupil);

    // Small vessels fade into the iris edge and become warmer at the
    // corners. Anchor winding to each eye rather than mirroring a tile.
    let column = (p.y+0.77*local_field(p*0.82,seed+3.)+0.24*p.x)*0.87;
    let vein = (1.-smoothstep(0.005,0.061,abs(fract(column)-0.5)))
        *smoothstep(-0.26,0.22,local_field(p*0.65,seed+6.));
    let corner = smoothstep(6.,14.,abs(p.x));
    let white = mix(vec3f(0.41,0.346,0.308),vec3f(0.36,0.20,0.17),corner);
    let vessel = vein*smoothstep(1.12,1.58,r);
    let sclera = white*exp2(0.081*fleck-vec3f(0.18,0.91,1.)*vessel);
    let blend = smoothstep(0.84,1.31,r+0.037*fleck+0.042*fibre);
    let tint = mix(inside,sclera,blend);
    let relief = vec2f(-spoke.y,spoke.x)*strand*(1.-ring)*pupil*0.24;
    let normal = normalize(vec3f(relief,1.));
    return vec2u(pack4x8unorm(vec4f(encode_srgb(0.5*tint),mix(0.34,0.125,blend))),
                 pack4x8unorm(vec4f(0.5+0.5*normal,1.)));
}
