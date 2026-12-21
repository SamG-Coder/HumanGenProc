// The paired genioglossus tips reach y=1543.7, z=103.2 mm in the
// registered assembly. They lie behind the lip seam. The tongue and
// sublingual glands occupy the same depth band. Transfer motion from
// the jaw to the oral floor before splitting the two lip banks.
fn mouth_weight(mm:vec3f, material:u32, influence:f32, internal:bool) -> f32 {
    if material==7u {
        return select(0.,influence*255./250.,influence<0.99);
    }
    if material==1u || material==8u {return influence;}
    let x=abs(mm.x);
    let y=mm.y;
    let z=mm.z;
    let cheek=smoothstep(-45.,48.,z)*smoothstep(1400.,1502.,y)*(1.-smoothstep(1524.,1595.,y));
    let floor=smoothstep(48.,77.,z)*(1.-smoothstep(1546.4,1557.,y))
        *smoothstep(1496.,1515.,y)*(1.-smoothstep(11.6,24.,x));
    if internal {
        // Include mandibular nodes at z=107.7..110.6 mm and transition
        // smoothly into the static tissue behind the jaw.
        let node=smoothstep(60.,90.,z)*(1.-smoothstep(1523.2,1535.,y))
            *smoothstep(1460.,1507.,y)*(1.-smoothstep(15.,34.,x));
        return max(floor,0.82*node);
    }
    let seam=1538.3-1.3*smoothstep(15.,28.,x);
    let u=min(1.,x/27.4);
    let aperture=pow(1.-u*u,1.3)*(1.-smoothstep(7.,32.,abs(y-1538.)));
    let lip=mix(0.74*cheek,select(0.,0.82,y<seam),aperture*smoothstep(101.74,111.5,z));
    return max(lip,floor*(1.-smoothstep(103.2,111.5,z)));
}

// Resolve the intersection in the donor between the genioglossus tips
// and the lower incisors. Fit the tissue between its own posterior and
// inferior extents and the lingual arch and lining, in the jaw frame.
// No rigid jaw or tooth is displaced by this soft-tissue correction.
fn oral_contact(rest:vec3f) -> vec3f {
    let mm = rest*1000.;
    let depth = smoothstep(53.07,73.26,mm.z);
    let arch = mix(94.25,89.84,smoothstep(2.,9.11,abs(mm.x)));
    let shift_y=(1531.36-1544.14)*saturate((mm.y-1514.41)/(1544.14-1514.41));
    let shift_z=(arch-103.26)*saturate((mm.z-53.07)/(103.26-53.07));
    return vec3f(0.,shift_y*depth,shift_z)*0.001;
}

fn jaw_vertex(v:PortraitVertex,rest:vec3f,material:u32,binding:u32,weight:f32,lingual:bool) -> PortraitVertex {
    if (binding&0x04000000u)!=0u {
        return PortraitVertex(v.position+camera.jaw_travel.w*vec3f(0.,-0.75,-0.45),v.normal);
    }
    var w=1.;
    if (binding&0x80000000u)==0u {
        if (binding&0x08000000u)!=0u {return v;}
        if material!=1u && material!=7u && material!=8u && (binding&0x32000000u)==0u {return v;}
        w=mouth_weight(rest*1000.,material,weight,(binding&0x02000000u)!=0u);
        if w<=0. {return v;}
    }
    let pivot=vec3f(0.,1.5849971,0.015000363);
    let q=camera.jaw_rotation;
    var contact=vec3f(0.);
    if lingual {
        contact=oral_contact(rest)*smoothstep(0.,0.003,-camera.jaw_travel.y);
    }
    let p=v.position+contact-pivot;
    let d=contact+camera.jaw_travel.xyz+2.*cross(q.xyz,cross(q.xyz,p)+q.w*p);
    let n=v.normal+2.*w*cross(q.xyz,cross(q.xyz,v.normal)+q.w*v.normal);
    return PortraitVertex(v.position+w*d,unit(n));
}
