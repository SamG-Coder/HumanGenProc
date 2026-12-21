// Shallow corrections in the registered surface before posing. Values
// are millimetres. Apply the same field to guide roots and skin, retaining
// the captured body proportions, all vertices, and the protected volume.
fn surface_offset(p: vec3f) -> vec3f {
    let x=abs(p.x);
    let y=p.y;
    let z=p.z;
    var v=rest_balance(p);
    if y>625. && y<885. && x>181. { v+=hand_section(p); }
    if y<129. { v+=foot_section(p); }
    if y>1050. && y<1175. && x>164. {
        // The medial elbow has a narrow ridge in the donor. Round the
        // last few mm without dragging the ribcage across the arm gap.
        let side=smoothstep(164.,172.,x)*(1.-smoothstep(181.,207.,x));
        let fall=tissue_band(y-1118.,8.4)*tissue_band(z+12.5,15.5);
        v.x=sign(p.x)*side*(3.9*fall-0.84*tissue_band(y-1116.,19.)*tissue_band(z+15.,22.));
        v.z-=1.8*tissue_band(y-1102.,16.)*tissue_band(x-217.,17.)*(1.-smoothstep(-65.,-36.,z));
    }
    if y>935. && y<1490. && x<177. {
        let edge=(1.-smoothstep(144.,177.,x))*smoothstep(935.,994.,y)*(1.-smoothstep(1440.,1490.,y));
        let front=smoothstep(50.,93.,z);
        let back=1.-smoothstep(-96.,-52.,z);
        let neck=1411.+0.149*x+3.*sin(x*0.062);
        let clavicle=tissue_band(y-neck,6.8)*tissue_band(x-69.,55.);
        let hollow=tissue_band(y-neck-11.,10.)*tissue_band(x-80.,40.);
        let notch=tissue_band(x,19.)*tissue_band(y-1412.,16.);
        let navel=tissue_band(x,8.2)*tissue_band(y-1035.,6.4);
        let midline=tissue_band(x,12.)*tissue_band(y-1146.,96.);
        let point=tissue_band(x-119.,5.5)*tissue_band(y-1296.,4.7);
        let base=tissue_band(y-1253.-(x-71.)*(x-71.)*0.0023,9.8)*tissue_band(x-79.,66.);
        v.z+=front*(2.1*point-2.3*base);
        let groove=tissue_band(x,14.)*tissue_band(y-1271.,174.);
        let blade=tissue_band(y-1309.,66.)*tissue_band(x-85.+(y-1309.)*0.18,32.);
        let lumbar=tissue_band(y-1144.,55.)*tissue_band(x-40.,111.);
        v.z+=edge*(front*(2.25*clavicle-1.91*hollow-2.4*notch-3.1*navel-1.27*midline)
            +back*(3.7*groove-2.33*blade-4.7*lumbar));
    }
    if y>362. && y<601. && x<167. {
        let knee=tissue_band(x-85.,27.);
        let cap=tissue_band(y-479.,29.)*knee;
        let tendon=tissue_band(y-438.,24.)*tissue_band(x-84.,13.);
        let rear=tissue_band(y-477.-0.11*(x-84.),10.)*tissue_band(x-84.,45.);
        let side=tissue_band(abs(x-84.)-33.,10.)*tissue_band(y-488.,22.);
        let ligament=tissue_band(y-455.,17.)*tissue_band(x-84.,18.);
        let medial=tissue_band(y-508.,25.)*tissue_band(x-45.,16.);
        let biceps=tissue_band(x-122.+0.16*(y-492.),11.)*tissue_band(y-503.,47.);
        let inner=tissue_band(x-48.-0.06*(y-499.),9.)*tissue_band(y-516.,54.);
        let back=1.-smoothstep(-54.,-18.,z);
        v.z+=smoothstep(13.,61.,z)*(2.4*medial-1.7*ligament);
        v.z-=back*(3.8*biceps+3.3*inner);
        v.x+=sign(p.x)*tissue_band(y-472.,29.)*(2.9*tissue_band(x-143.,9.)-1.4*medial);
        v.z+=smoothstep(35.,73.,z)*(4.24*cap+1.25*tendon-2.02*side)
            +2.21*(1.-smoothstep(-55.,-26.,z))*rear;
    }
    if y>12. && y<151. && z>6. && z<188. {
        // Low instep ridges along the existing metatarsal rays.
        let spread=0.16*(z-77.);
        let rise=tissue_band(z-82.,52.)*smoothstep(12.,34.,y)
            *(1.-smoothstep(85.,151.,y))*smoothstep(6.,27.,z)*(1.-smoothstep(153.,188.,z));
        v.y+=rise*(0.94*tissue_band(x-81.+spread,4.1)
            +0.68*tissue_band(x-92.+spread*0.27,3.8)+0.54*tissue_band(x-104.-spread*0.33,4.5));
    }
    return v;
}

fn contour(v: Vertex, n: vec3f) -> PosedVertex {
    let p=v.rest*1000.;
    if p.y>1490. || p.y< -11. {
        return PosedVertex(v.world,n);
    }
    let delta=surface_offset(p);
    let a=vec3f(0.5,0.,0.);
    let dx=vec3f(1.,0.,0.)+surface_offset(p+a)-surface_offset(p-a);
    let dy=vec3f(0.,1.,0.)+surface_offset(p+a.yxz)-surface_offset(p-a.yxz);
    let dz=vec3f(0.,0.,1.)+surface_offset(p+a.zyx)-surface_offset(p-a.zyx);
    // Hair stores a tangent. Surface normals transform by the cofactor.
    let normal=select(mat3x3f(cross(dy,dz),cross(dz,dx),cross(dx,dy))*n,
                      mat3x3f(dx,dy,dz)*n,v.material==7u);
    return PosedVertex(v.world+0.001*delta,unit(normal));
}
