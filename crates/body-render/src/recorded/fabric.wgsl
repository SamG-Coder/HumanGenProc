// One-way elastic fabric. Read the evaluated body transforms and the
// original garment, write only a private pair of panel buffers. Solving
// from this pose gives the same result during playback and random seeks.
@group(0) @binding(10) var<storage,read> pattern: array<u32>;
@group(0) @binding(11) var<storage,read> prior: array<FabricPoint>;
@group(0) @binding(12) var<storage,read_write> following: array<FabricPoint>;

fn fabric_rest(i: u32) -> vec3f {
    let k=6u*i;
    let p = bitcast<vec3f>(vec3u(pattern[k],pattern[k+1u],pattern[k+2u]));
    if camera.viewport.z > 0. {
        return composition_point(thigh_fit(p,vec3f(0.,1.,0.),10u).position,false);
    }
    return composition_point(p,false);
}

fn turn_vector(pose: RigidPose, v: vec3f) -> vec3f {
    let q = pose.real;
    return v + (2./dot(q,q))*cross(q.xyz,cross(q.xyz,v)+q.w*v);
}

@compute @workgroup_size(128)
fn fabric_follow(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x;
    if i >= arrayLength(&following) { return; }
    let p = fabric_rest(i);
    let q = deformations[recording.data[1]+i];
    let n = unit(unpack4x8snorm(pattern[6u*i+3u]).xyz);
    let gap = unpack2x16float(recording.data[recording.data[11]+i]);
    let clearance = mix(gap.x,gap.y,camera.motion.y);
    following[i] = FabricPoint(vec4f(p+pose_displacement(p,q),clearance),
                              vec4f(turn_vector(q,n),0.));
}

// The original directed triangle fans supply the stretch edges, diagonal
// shear edges and the rest curvature. Each thread updates one vertex.
// Clamp inward travel against the local moving contact plane. Normal
// separation and tangential sliding remain free in the cloth interior.
@compute @workgroup_size(128)
fn fabric_relax(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x;
    if i >= arrayLength(&following) { return; }
    let graph = recording.data[10];
    let start = recording.data[graph+i];
    let old = prior[i];
    if (start & 0x80000000u) != 0u {
        following[i] = old;
        return;
    }
    let end = recording.data[graph+i+1u] & 0x7fffffffu;
    let rest = fabric_rest(i);
    let pose = deformations[recording.data[1]+i];
    let anchor_position = rest+pose_displacement(rest,pose);
    let p = old.position.xyz;
    var stretch = vec3f(0.);
    var bend = vec3f(0.);
    for (var h=start;h<end;h++) {
        let j = recording.data[graph+h] & 65535u;
        let edge = prior[j].position.xyz-p;
        let flat = fabric_rest(j)-rest;
        stretch += edge*(1.-length(flat)*inverseSqrt(max(dot(edge,edge),1e-14)));
        bend += edge-turn_vector(pose,flat);
    }
    let corrected = p+(0.5*stretch + 0.25*bend)/f32(end-start);
    let n = old.normal.xyz;
    let lift = max(0.,dot(anchor_position-corrected,n)-old.position.w);
    following[i] = FabricPoint(vec4f(corrected+lift*n,old.position.w),old.normal);
}

// Recompute shading from the deformed triangles. Rotating the rest normals
// would leave the highlights fixed to the cut even as the fabric bends.
@compute @workgroup_size(128)
fn fabric_finish(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x;
    if i >= arrayLength(&following) { return; }
    let graph = recording.data[10];
    let start = recording.data[graph+i] & 0x7fffffffu;
    let end = recording.data[graph+i+1u] & 0x7fffffffu;
    let p = prior[i].position.xyz;
    var normal = vec3f(0.);
    for (var h=start;h<end;h++) {
        let link = recording.data[graph+h];
        let a = prior[link & 65535u].position.xyz-p;
        let b = prior[link >> 16u].position.xyz-p;
        let n = cross(a,b);
        normal += n*inverseSqrt(max(dot(n,n),1e-18));
    }
    if dot(normal,normal) < 1e-8 { normal=prior[i].normal.xyz; }
    following[i] = FabricPoint(vec4f(p,1.), vec4f(unit(normal),0.));
}
