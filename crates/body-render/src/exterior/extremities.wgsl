// Dorsal tendons, articular surfaces and pads in registered millimetres.
// The same landmarks drive surface offsets and shading. The donor's thumb
// is opposed and has a different tangent frame to the four finger chains.
const RAYS = array<vec4f,4>(
    vec4f(202.,700.,717.,736.),
    vec4f(224.,678.,704.,741.),
    vec4f(248.,672.,702.,746.),
    vec4f(276.,679.,707.,744.)
);

fn arch(u:f32, start:f32, end:f32, feather:f32) -> f32 {
    return smoothstep(start-feather,start,u)*(1.-smoothstep(end,end+feather,u));
}

fn tendon(x:f32, y:f32, ray:vec4f) -> f32 {
    let line=mix(ray.x,243.+(ray.x-242.)*.36,smoothstep(ray.w,860.,y));
    return tissue_band(x-line,2.93)*arch(y,ray.w+7.,821.,24.);
}

fn hand_vessels(p:vec3f) -> f32 {
    let x=abs(p.x);
    let y=p.y;
    let u=(y-791.)*.061;
    let stem=232.+4.2*sin(u)+2.*sin(2.25*u+sign(p.x));
    let arch1=stem-0.49*(813.-y)+1.5*cos(.11*y);
    let arch2=stem+0.54*(799.-y)-1.9*sin(.167*y);
    let radial=266.-.12*(y-790.)+2.7*sin(.091*y-.7);
    let forks=max(tissue_band(x-arch1,2.7)*arch(y,770.,810.,13.),
                  tissue_band(x-arch2,2.3)*arch(y,761.,795.,10.));
    let trunk=tissue_band(x-stem,3.25)*arch(y,793.,856.,20.);
    return max(.82*forks,max(trunk,.61*tissue_band(x-radial,2.15)*arch(y,765.,862.,20.)));
}

fn hand_section(p:vec3f) -> vec3f {
    let x=abs(p.x);
    let y=p.y;
    let z=p.z;
    let back=1.-smoothstep(3.,19.,z);
    let palm=smoothstep(7.,23.,z);
    var lift=0.;
    var radius=0.;
    var pad=0.;
    for (var i=0u;i<4u;i+=1u) {
        let ray=RAYS[i];
        let u=x-ray.x;
        let mcp=tissue_band(y-ray.w,9.6);
        let pip=tissue_band(y-ray.z,6.1);
        let dip=tissue_band(y-ray.y,5.2);
        let ridge=tissue_band(u,6.4);
        let top=tissue_band(u,9.4);
        // Model the bony end of each metacarpal separately from the
        // narrower extensor path and the hollow between adjacent rays.
        lift+=back*(2.65*ridge*mcp+1.48*tendon(x,y,ray)-.75*top*tissue_band(y-ray.w+12.,7.));
        let finger=1.-smoothstep(6.+max(718.-y,0.)*.28,18.+max(718.-y,0.)*.28,z);
        lift+=finger*ridge*(1.48*pip+1.01*dip-.43*tissue_band(y-ray.z+9.,5.));
        radius+=(1.05*pip+.71*dip-.34*tissue_band(y-ray.z+11.,5.))*u*.117*top;
        pad+=top*(1.8*tissue_band(y-ray.w+3.,8.)+1.2*tissue_band(y-ray.z+9.,5.3));
    }
    let ulna=tissue_band(x-218.,8.)*tissue_band(y-838.,8.6);
    let wrist=tissue_band(y-847.,11.)*tissue_band(x-260.,18.);
    lift+=back*(1.82*ulna+.93*hand_vessels(p)+.72*wrist);
    let thenar=tissue_band(x-283.+.19*(y-781.),13.)*tissue_band(y-786.,25.);
    let hypothenar=tissue_band(x-222.,12.)*tissue_band(y-790.,27.);
    let bowl=tissue_band(x-252.,14.)*tissue_band(y-772.,16.);
    pad+=2.96*thenar+2.09*hypothenar-2.03*bowl;
    let thumb=tissue_band(x-312.,11.)*tissue_band(y-745.+.22*(x-309.),5.3);
    let web=tissue_band(x-293.,8.4)*tissue_band(y-768.,17.);
    let root=tissue_band(x-257.,27.)*tissue_band(y-794.,25.);
    let distal=tissue_band(x-314.,10.)*tissue_band(y-732.,8.1);
    lift+=.8*root*back;
    pad-=.9*web;
    let field=smoothstep(182.,192.,x)*arch(y,644.,862.,18.);
    return field*vec3f(sign(p.x)*(radius+.72*thumb-1.05*distal),-.84*distal,palm*pad-lift-1.3*thumb+.85*distal);
}

fn foot_vessels(p:vec3f) -> f32 {
    let x=abs(p.x);
    let z=p.z;
    let s=sign(p.x);
    let arch1=112.+.17*(z-125.)+3.5*sin(z*.092+s);
    let arch2=91.-.31*(z-88.)+1.5*cos(.133*z+s);
    return max(tissue_band(x-arch1,2.7)*arch(z,34.,129.,20.),
               tissue_band(x-arch2,2.4)*arch(z,38.,101.,24.));
}

fn foot_section(p:vec3f) -> vec3f {
    let x=abs(p.x);
    let y=p.y;
    let z=p.z;
    let up=smoothstep(4.,18.,y)*(1.-smoothstep(79.,127.,y));
    var lift=0.;
    for(var i=0u;i<5u;i+=1u){
        let u=f32(i);
        let start=71.+15.3*u;
        let base=150.-3.2*u*u*.69;
        let line=mix(85.+3.2*u,start,smoothstep(14.,158.,z));
        let width=select(3.0,4.3,i==0u);
        lift+=tissue_band(x-line,width)*arch(z,43.,base-7.,29.);
        let joint=tissue_band(x-start,7.)*tissue_band(z-base,10.);
        lift+=1.8*joint;
    }
    let inner=tissue_band(x-48.,9.)*tissue_band(z-41.,39.);
    let heel=tissue_band(z+45.,21.)*tissue_band(y-12.,16.);
    let hollow=tissue_band(y-40.,12.)*tissue_band(z+30.,13.);
    let edge=tissue_band(abs(x-86.)-26.,13.);
    let ext=up*(.95*lift+1.12*foot_vessels(p));
    let taper=arch(y,5.,105.,16.);
    return vec3f(sign(p.x)*edge*(.94*heel-1.9*hollow)*taper,
        ext+3.2*inner*arch(y,0.,26.,10.),0.);
}
