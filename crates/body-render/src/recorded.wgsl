// The table stores offsets in 32-bit words, followed by the T09 draw
// permutation, sparse group rows, packed group IDs, original f32 weights,
// and a sampled index field for layers without the skin's topology.
struct Recording {
    bones: array<RigidPose, 180>,
    data: array<u32>,
}
@group(0) @binding(3) var<storage, read> recording: Recording;
@group(0) @binding(4) var<storage, read> roots: array<u32>;
@group(0) @binding(5) var<storage, read> deformations: array<RigidPose>;
@group(0) @binding(6) var<storage, read_write> output_poses: array<RigidPose>;

struct FabricPoint {
    position: vec4f,
    normal: vec4f,
}
@group(0) @binding(9) var<storage,read> fitted_cloth: array<FabricPoint>;

fn byte_at(base: u32, i: u32) -> u32 {
    return (recording.data[base + (i >> 2u)] >> ((i & 3u)*8u)) & 255u;
}

fn apply_row(row: u32) -> RigidPose {
    let entry = recording.data[5] + row;
    let end = recording.data[entry + 1u];
    var pose = RigidPose(vec4f(0.), vec4f(0.));
    for (var i=recording.data[entry]; i<end; i++) {
        let bone_id = byte_at(recording.data[6], i);
        let weight = bitcast<f32>(recording.data[recording.data[7] + i]);
        let q = recording.bones[bone_id];
        pose.real += q.real * weight;
        pose.dual += q.dual * weight;
    }
    return pose;
}

// An attachment can share its transform with dozens of hair ribbon
// vertices. Visit all original group memberships only once per pose.
@compute @workgroup_size(128)
fn bind_recording(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x;
    if i >= arrayLength(&output_poses) { return; }
    if i < 8u {
        // Fitting helpers have no skin weights and are never drawn.
        output_poses[i] = RigidPose(vec4f(0.,0.,0.,1.), vec4f(0.));
        return;
    }
    var pose = apply_row(i);
    if i >= recording.data[1] {
        pose = blend_pose(pose, apply_row(i + recording.data[2]), camera.motion.y);
    }
    let norm = inverseSqrt(dot(pose.real,pose.real));
    output_poses[i] = RigidPose(pose.real*norm, pose.dual*norm);
}

fn node_pose(i: u32) -> RigidPose {
    return recording.bones[byte_at(recording.data[8],i)];
}

fn plane_pose(i: u32, f: vec2f) -> RigidPose {
    let a = blend_pose(node_pose(i),node_pose(i+1u),f.x);
    let b = blend_pose(node_pose(i+81u),node_pose(i+82u),f.x);
    return blend_pose(a,b,f.y);
}

// Optional inner surfaces do not share T09 vertex IDs. Interpolate
// the nearest source assignments on the reference volume for these.
fn field_pose(position: vec3f) -> RigidPose {
    let u = clamp((position+vec3f(0.40,0.06,0.28))*100.,vec3f(0.),vec3f(80.,186.,56.));
    let v = min(vec3u(u),vec3u(79u,185u,55u));
    let f = u-vec3f(v);
    let i = v.x + 81u*(v.y+187u*v.z);
    return blend_pose(plane_pose(i,f.xy), plane_pose(i+15147u,f.xy),f.z);
}

fn follicle_pose(position: vec3f, base: u32, point: u32) -> RigidPose {
    let stride = roots[base];
    var i = 0u;
    if stride != 0u {
        i = base+1u+3u*(point/stride);
    } else {
        // A trimmed guide can end early. The prefix count locates its
        // triangle without keeping a redundant record per ribbon vertex.
        let j = base+1u+2u*(point >> 5u);
        let mask = 0xffffffffu >> (31u - (point & 31u));
        i = base+roots[j]+3u*countOneBits(roots[j+1u] & mask);
    }
    if (roots[i] & 0x3ffffu) < 8u { return field_pose(position); }
    return attachment_pose(i);
}

// Both refined T09 points and guide roots use three original skin weights.
fn attachment_pose(i: u32) -> RigidPose {
    var result = RigidPose(vec4f(0.),vec4f(0.));
    for (var k=0u;k<3u;k++) {
        let word = roots[i+k];
        let pose = deformations[word & 0x3ffffu];
        let w = f32(word >> 18u) / 16383.;
        result.real += pose.real*w;
        result.dual += pose.dual*w;
    }
    return result;
}

// Runs are sorted by first page vertex. The original per-structure
// weights, including small additional influences, travel with the vertex.
fn muscle_pose(page:u32,index:u32,position:vec3f) -> RigidPose {
    var lo=0u;
    var hi=recording.data[page];
    while lo<hi {
        let mid=(lo+hi)/2u;
        let run=page+1u+4u*mid;
        let start=recording.data[run];
        if index<start { hi=mid; continue; }
        if index>=start+recording.data[run+1u] { lo=mid+1u; continue; }
        let width=recording.data[run+2u];
        let base=recording.data[12]+recording.data[run+3u];
        var pose=RigidPose(vec4f(0.),vec4f(0.));
        for(var k=0u;k<width;k++){
            let i=(index-start)*width+k;
            let pair=recording.data[base+(i>>1u)]>>((i&1u)*16u);
            let w=(pair>>8u)&255u;
            if w==0u {continue;}
            let q=recording.bones[pair&255u];
            pose.real+=q.real*f32(w);
            pose.dual+=q.dual*f32(w);
        }
        let inv=inverseSqrt(dot(pose.real,pose.real));
        return RigidPose(pose.real*inv,pose.dual*inv);
    }
    return field_pose(position);
}

fn recorded_vertex(position: vec3f, normal: vec3f, binding_id: u32, index: u32) -> PosedVertex {
    if (binding_id & 0x40000000u) != 0u {
        return apply_recorded(position, normal, recording.bones[binding_id & 255u]);
    }
    if (binding_id & 0x20000000u) != 0u {
        return apply_recorded(position,normal,muscle_pose(binding_id & 0x1fffffffu,index,position));
    }
    var pose: RigidPose;
    switch binding_id {
        case 0u: { pose = field_pose(position); }
        case 1u: { pose = deformations[recording.data[recording.data[4]+index]]; }
        case 2u: { pose = deformations[recording.data[1]+index]; }
        case 3u: { pose = recording.bones[recording.data[9]]; }
        default: { pose = follicle_pose(position, binding_id-5u, index/2u); }
    }
    return apply_recorded(position, normal, pose);
}

fn apply_recorded(position: vec3f, normal: vec3f, pose: RigidPose) -> PosedVertex {
    let q = pose.real;
    let turn = cross(q.xyz, cross(q.xyz,normal) + q.w*normal);
    return PosedVertex(position+pose_displacement(position,pose), normal+(2./dot(q,q))*turn);
}
