// Rest-to-world dual quaternions, XYZW. The walk evaluator puts the
// rotations in one hemisphere. Leave the weighted sum unnormalised until
// applying it, so a joint chain costs just one reciprocal per sample.
struct RigidPose {
    real: vec4f,
    dual: vec4f,
}

struct PosedVertex {
    position: vec3f,
    normal: vec3f,
}

fn bone(i: u32) -> RigidPose {
    return RigidPose(camera.bones[2u*i], camera.bones[2u*i+1u]);
}

fn blend_pose(a: RigidPose, b: RigidPose, t: f32) -> RigidPose {
    return RigidPose(mix(a.real,b.real,t), mix(a.dual,b.dual,t));
}

// Almost linear through the middle of the joint. The two quadratic
// ends meet the rigid regions with zero slope.
fn joint_ramp(x: f32, ease: f32) -> f32 {
    let t = clamp(x,-1.,1.);
    let rim = max(abs(t)-1.+ease,0.);
    return 0.5+(t-sign(t)*rim*rim*(0.5/ease))/(2.-ease);
}

fn posed_up(q: vec4f) -> vec3f {
    let up = vec3f(0.,1.,0.);
    return up + (2./dot(q,q))*cross(q.xyz,cross(q.xyz,up)+q.w*up);
}

fn knee_pose(y: f32, side: u32) -> RigidPose {
    // Join the two rigid axes with a curve tangent to both. Rotating
    // every cross-section around the same centre instead would make
    // the back of a flexed thigh hook outwards below the hem.
    let half_span = 0.105;
    let h = y-select(0.478517,0.479581,side==4u);
    if h <= -half_span {
        return bone(side+1u);
    }
    if h >= half_span {
        return bone(side);
    }
    let shin = bone(side+1u);
    let thigh = bone(side);
    let t = h/half_span;
    let bend = blend_pose(shin,thigh,joint_ramp(t,0.25));
    // Integral of the thigh weight between -1 and t. Integrating the
    // changing tangent gives the centreline. Retain the dual quaternion
    // rotation for the transverse section so its width stays intact.
    let rim = max(abs(t)-0.75,0.);
    let distance = half_span*(0.5*(t+1.)
        + (0.5*(t*t-1.)-(rim*rim*rim-0.015625)/1.5)/1.75);
    let lower = posed_up(shin.real);
    let offset = distance*(posed_up(thigh.real)-lower)
               + h*(lower-posed_up(bend.real));
    let q = bend.real;
    let shift = vec4f(q.w*offset+cross(offset,q.xyz),-dot(offset,q.xyz));
    return RigidPose(q,bend.dual+0.5*shift);
}

// Coordinates below are metres in the pinned assembly. Each side has
// thigh, shin, foot, toes, clavicle, upper arm, forearm and hand.
fn lower_limb(p: vec3f, side: u32) -> RigidPose {
    if p.y < 0.14 {
        let toes = smoothstep(0.114,0.151,p.z);
        let foot = blend_pose(bone(side+2u),bone(side+3u),toes);
        // Keep the sole rigid at contact. The ankle crease rises over the instep.
        let shin = smoothstep(0.026,0.107,p.y-0.48*max(p.z,0.));
        return blend_pose(foot,bone(side+1u),shin);
    }
    return knee_pose(p.y,side);
}

fn hips(p: vec3f, leg: f32) -> RigidPose {
    // Keep each cuff fixed to its leg, even where it crosses X=0.
    // Spread the transition between the last skin rim at 625 mm and
    // the joined rows above 724 mm, where both sides share one field.
    let cuff = leg*(1.-joint_ramp((p.y-0.6745)/0.0495,0.125));
    // Keep the panel outside each hip axis on its thigh up to the fold.
    // Ease the change of direction at the inseam, where both vertical
    // and lateral influences change, then widen the blend over the seat.
    let width = mix(0.088,0.126,smoothstep(0.724,0.872,p.y));
    let x = clamp(p.x/width,-1.,1.);
    let across = joint_ramp(x*(0.9+0.1*x*x),0.18);
    let left = across*(1.-abs(cuff)) + max(cuff,0.);
    let legs = blend_pose(bone(12u),bone(4u),left);
    return blend_pose(legs,bone(0u),smoothstep(0.724,0.946,p.y));
}

fn upper_limb(y: f32, side: u32) -> RigidPose {
    if y > 1.184 {
        return bone(side+5u);
    }
    // Distribute forearm twist from the elbow towards the wrist. Keep the
    // palm, all five fingers and their attachments on a single transform.
    let forearm = blend_pose(bone(side+7u),bone(side+6u),smoothstep(0.880,1.073,y));
    return blend_pose(forearm,bone(side+5u),smoothstep(1.040,1.184,y));
}

fn arm_weight(p: vec3f) -> f32 {
    // In the rest capture the gap beside the elbow is only millimetres
    // wide. Follow its changing depth and width across all compositions.
    // Broaden the blend where the surfaces meet below the shoulder.
    let wrist = smoothstep(0.675,0.830,p.y)*(1.-smoothstep(0.847,0.945,p.y));
    let elbow = smoothstep(0.922,1.095,p.y);
    let x = abs(p.x)+wrist*clamp(0.30*p.z,-0.010,0.010)
          - elbow*clamp((p.z+0.010)*0.13,-0.006,0.012);
    let edge = 0.184+0.020*wrist-0.0175*elbow+0.0095*smoothstep(1.110,1.175,p.y);
    let width = 0.004-0.0017*elbow;
    let separate = smoothstep(edge-width,edge+width,x);
    let joined = smoothstep(0.127,0.220,x)*(1.-smoothstep(1.350,1.470,p.y));
    return mix(separate,joined,smoothstep(1.108,1.205,p.y));
}

fn axial_pose(p: vec3f, side: u32) -> RigidPose {
    if p.y < 1.214 {
        return blend_pose(bone(0u),bone(1u),smoothstep(0.946,1.176,p.y));
    }
    let collar = smoothstep(0.022,0.165,abs(p.x))*smoothstep(1.214,1.410,p.y)
               * (1.-smoothstep(1.430,1.506,p.y));
    let shoulder = blend_pose(bone(1u),bone(side+4u),collar);
    let neck = blend_pose(shoulder,bone(2u),smoothstep(1.414,1.510,p.y));
    // Incline the head boundary under the chin. The jaw, eyes, lids and
    // facial fibres above it all accompany the skull.
    let chin = 0.047*smoothstep(0.025,0.087,p.z);
    return blend_pose(neck,bone(3u),smoothstep(1.491,1.558,p.y+chin));
}

fn skin_pose(p: vec3f, material: u32, cuff: f32) -> RigidPose {
    if p.y >= 1.558 {
        return bone(3u);
    }
    if material == 10u {
        return hips(p,sign(cuff));
    }
    let side = select(12u,4u,p.x>=0.);
    if p.y <= 0.625 {
        return lower_limb(p,side);
    }
    var arm = 0.;
    if abs(p.x) > 0.12 && p.y < 1.470 {
        arm = arm_weight(p);
        if arm >= 1. {
            return upper_limb(p.y,side);
        }
    }
    var core: RigidPose;
    if p.y < 0.946 {
        core = hips(p,sign(p.x));
    } else {
        core = axial_pose(p,side);
    }
    if arm == 0. {
        return core;
    }
    return blend_pose(core,upper_limb(p.y,side),arm);
}

fn pose_displacement(position: vec3f, pose: RigidPose) -> vec3f {
    let q = pose.real;
    let d = pose.dual;
    // Combine q p q* and 2 d q*. A component of d parallel to q has zero
    // vector part after multiplying by q*, so it needs no correction here.
    let delta = cross(q.xyz,cross(q.xyz,position)+q.w*position+d.xyz)
              + q.w*d.xyz - d.w*q.xyz;
    return (2./dot(q,q))*delta;
}

fn pose_vertex(position: vec3f, normal: vec3f, material: u32, cuff: f32) -> PosedVertex {
    if camera.motion.x <= 0. {
        return PosedVertex(position,normal);
    }
    let pose = skin_pose(position,material,cuff);
    let q = pose.real;
    let delta = pose_displacement(position,pose);
    let turn = cross(q.xyz,cross(q.xyz,normal)+q.w*normal);
    var result = PosedVertex(position+delta,normal+(2./dot(q,q))*turn);
    let hair = material == 7u;
    if (hair || material == 1u || material == 10u) && position.y < 1.558 &&
       (position.y < 0.14 || position.y > 0.36) && dot(normal,normal)>0.1 {
        // Account for changing weights across the surface. Differentiate
        // along its two tangents, or just along the strand for a ribbon.
        let axis = select(vec3f(0.,1.,0.),vec3f(1.,0.,0.),abs(normal.y)>0.7);
        var tangent = select(normalize(cross(axis,normal)),normal,hair);
        var first = vec3f(0.);
        var changed = false;
        for (var i=0u; i<select(2u,1u,hair); i++) {
            let probe = position + tangent*0.0005;
            let at_probe = skin_pose(probe,material,cuff);
            let gradient = (pose_displacement(probe,at_probe)-delta)*2000.;
            changed = changed || any(abs(gradient) > vec3f(0.0001));
            if i==0u {
                first = tangent+gradient;
                tangent = cross(normal,tangent);
            } else {
                first = cross(first,tangent+gradient);
            }
        }
        if changed && dot(first,first)>1e-8 {
            result.normal = normalize(first);
        }
    }
    return result;
}
