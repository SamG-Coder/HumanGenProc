// Joint and surface landmarks in the registered adult rest frame. In
// millimetres so a short finger does not acquire an adult wrist's folds.
fn tissue_band(distance_mm: f32, radius: f32) -> f32 {
    let u = distance_mm/radius;
    return exp2(-u*u);
}

fn flesh(p: vec3f) -> vec4f {
    let x = abs(p.x);
    let y = p.y;
    let z = p.z;
    var heat = 0.;
    var dry = 0.;
    var exposed = 0.;
    if y<632. {
        let front=smoothstep(6.,61.,z);
        let knee=tissue_band(y-474.,38.)*front;
        let ankle=tissue_band(y-67.,29.)*smoothstep(18.,45.,abs(x-89.));
        let toes=smoothstep(128.,186.,z);
        let border=1.-smoothstep(0.,21.,y);
        heat=1.13*knee+0.57*ankle+0.48*toes+0.35*border;
        dry=knee+0.62*ankle+0.76*border;
        exposed=0.52*front+0.24;
    } else if x>181. && y<1320. {
        let fingers=1.-smoothstep(693.,760.,y);
        let back=1.-smoothstep(0.,24.,z);
        let knuckles=tissue_band(y-746.,16.)*back;
        let elbow=tissue_band(y-1093.,37.)*(1.-smoothstep(-60.,-16.,z));
        let thumb=smoothstep(293.,315.,x)*(1.-smoothstep(734.,771.,y));
        heat=0.66*fingers+0.8*knuckles+0.62*thumb+0.85*elbow;
        dry=0.66*knuckles+elbow;
        exposed=(0.47+0.53*back)*(1.-smoothstep(1070.,1170.,y));
    } else {
        let collar=tissue_band(y-1423.,65.);
        let shoulder=smoothstep(129.,208.,x);
        heat=collar*(0.24+0.22*shoulder);
        exposed=0.23*collar;
    }
    let coarse=local_field(p.xy*0.024+p.z*vec2f(0.012,-0.023),camera.skin.w*107.);
    let variation=0.09*coarse*camera.sculpt[3].z;
    let pigment=heat*vec3f(0.033,-0.163,-0.122)+dry*vec3f(-0.09,-0.085,-0.07)
        +exposed*vec3f(-0.075,-0.106,-0.14)+variation*vec3f(0.62,1.,1.09);
    return vec4f(exp2(pigment),0.041*dry+0.04*coarse-0.018*heat);
}

fn hand_fold(p: vec3f, palm: bool, drift: f32) -> f32 {
    let x=abs(p.x);
    let y=p.y;
    // Rest crease heights on the four phalangeal chains. The thumb
    // turns out of the palm and has a single interphalangeal joint.
    let ray=select(0u,1u,x>211.)+select(0u,1u,x>235.)+select(0u,1u,x>261.);
    let joint=RAYS[ray];
    let u=x-joint.x;
    let curve=select(-1.,1.,palm)*(u*u*0.016+0.051*u);
    let d=vec3f(y+curve+drift)-joint.yzw;
    let span=1.-smoothstep(6.2,13.7,abs(u));
    var folds=span*(0.67*skin_fold(d.x*1.8)+skin_fold(d.y*1.32)
        +0.46*skin_fold((d.y-2.45)*1.94)+0.85*skin_fold(d.z*1.4));
    let thumb=smoothstep(291.,304.,x);
    let line=y-745.+0.28*(x-311.)+drift;
    folds+=thumb*(0.87*skin_fold(1.13*line)+0.54*skin_fold(1.7*(line-2.7)));
    if palm {
        let dist=x-255.;
        let transverse=y-759.+0.29*dist+0.003*dist*dist+drift;
        let long=y-773.-0.36*dist+0.0014*dist*dist+0.8*drift;
        let base=x-270.-0.015*(y-803.)*(y-803.)+drift;
        let inner=smoothstep(758.,779.,y)*(1.-smoothstep(807.,832.,y));
        folds+=1.20*skin_fold(transverse*1.24)*(1.-smoothstep(253.,275.,x))
            +skin_fold(long*1.17)*(1.-smoothstep(265.,293.,x))*smoothstep(206.,231.,x)
            +1.24*skin_fold(base*1.13)*inner;
        let wrist=y-827.-0.16*dist+drift;
        folds+=0.65*(skin_fold(wrist*1.13)+0.57*skin_fold((wrist-6.6)*1.65))*tissue_band(dist,28.);
        return folds*(0.60+0.25*drift);
    }
    let crease=joint_wrinkles(d.y,u,drift,9.);
    let tip=joint_wrinkles(d.x,u*.79,drift,5.6);
    let mcp=joint_wrinkles(d.z,u*.81,drift,13.);
    let wrist=y-839.+.12*(x-241.);
    let cuff=joint_wrinkles(wrist,(x-241.)*.25,drift,11.);
    return .38*folds+span*(.79*crease+.52*tip+.74*mcp)+.41*cuff;
}

fn joint_wrinkles(d:f32, u:f32, drift:f32, length:f32) -> f32 {
    let slant=drift+.064*u;
    let q=d+.057*u*u+slant;
    let centre=skin_fold(1.84*q);
    let inner=skin_fold(2.06*(d+2.85-.075*u+drift*.68))
           +.73*skin_fold(2.62*(d-2.43+.16*u+drift*.6));
    let outer=skin_fold(2.4*(q+4.43-.057*u*u))
           +.72*skin_fold(2.31*(d-4.74+.087*u*u+drift));
    let fine=sin(d*3.71+.087*u*u+2.14*drift);
    return tissue_band(d,length)*(.66*centre+.59*inner+.31*outer+.126*fine)*(.86+.29*drift);
}

fn foot_fold(p: vec3f, drift: f32) -> f32 {
    let x=abs(p.x);
    var joint=vec2f(72.,179.);
    if x>83. { joint=vec2f(90.,177.); }
    if x>98. { joint=vec2f(104.,169.); }
    if x>113. { joint=vec2f(119.,156.); }
    if x>128. { joint=vec2f(133.,144.); }
    let u=x-joint.x;
    let line=p.z-joint.y+drift+0.018*u*u+0.14*u;
    let width=select(5.,8.,x<83.);
    let toe=skin_fold(line*1.42)+0.48*skin_fold((line-2.6)*1.66);
    let tendon=tissue_band(u,width)*smoothstep(4.,16.,p.y);
    let small=joint_wrinkles(line-1.3,u*.6,drift,6.1);
    return (.54*toe+.61*small)*tendon;
}

// Relief in mm. The cuticle follows the registered keratin plate instead
// of fitting an oval to the projected fingertip.
// The short, branching lines on the backs of the hands and feet are
// stretched along different directions from the larger flexion creases.
// Warp both coordinates in the bind frame so the grain stays on the skin.
fn reticulum(q:vec2f, seed:f32, warp:f32, small:f32)->f32 {
    let skew=vec2f(.79*q.x+.36*q.y, .95*q.y-.28*q.x)+vec2f(warp,small)*.52;
    let left=abs(local_field(skew*vec2f(.24,.81),seed+65.));
    let right=abs(local_field(skew.yx*vec2f(.27,.92),seed+57.));
    return (.69*tissue_band(left,.072)+.33*tissue_band(right,.067)-.214)
        *(.86+small*.35);
}

fn body_relief(s: vec4f, row: u32, palm: bool, seed: f32) -> vec4f {
    let p=s.xyz*1000.;
    let fine=row<4608u;
    let finger=row<3328u;
    let q=select(p.xy+p.z*vec2f(-0.60,0.25),p.xz,!finger && fine);
    let warp=local_field(q*0.154,seed+7.);
    let small=local_field(q*0.83,seed+15.);
    let grain=local_field(q*1.43+p.z*0.34,seed+11.);
    let drift=warp*1.17+small*0.28;
    let border=abs(s.w)-4.;
    let plate=smoothstep(-0.11,0.45,border);
    let cuticle=tissue_band(border+0.08,0.235);
    var fold=0.;
    if finger {
        fold=hand_fold(p,palm,drift);
    } else if fine {
        fold=foot_fold(p,drift);
    }
    if fine {
        let lines=reticulum(q,seed,warp,small);
        fold+=lines*select(.49,.37,palm && finger);
    }
    let pore=0.093*grain+0.054*small;
    let height=(1.-plate)*(pore*camera.sculpt[3].y-0.312*fold)
        +0.14*plate-0.091*cuticle;
    return vec4f(height,fold,cuticle,plate);
}

fn body_slope(t: u32, p: vec3f, h: f32, row: u32, palm: bool, seed: f32) -> f32 {
    let point=skin_points[t];
    let d=distance(point.xyz,p)*1000.;
    if point.w==0. || d>3. || d<0.09 {return 0.;}
    return (body_relief(point,row,palm,seed).x-h)/d;
}

fn body_map(id: vec2u, t: u32, n: u32) -> vec2u {
    let s=skin_points[t];
    let p=s.xyz*1000.;
    var slope=vec2f(0.);
    var pigment=vec3f(1.);
    var rough=0.484;
    if s.w!=0. {
        let seed=17.+floor(camera.skin.w*1024.);
        let palm=id.x<512u;
        let hand=id.y<3328u;
        let fine=id.y<4608u;
        let q=select(p.xy+p.z*vec2f(-0.60,0.25),p.xz,!hand && fine);
        let micro=body_relief(s,id.y,palm,seed);
        let dx=body_slope(t+1u,s.xyz,micro.x,id.y,palm,seed)-body_slope(t-1u,s.xyz,micro.x,id.y,palm,seed);
        let dy=body_slope(t+n,s.xyz,micro.x,id.y,palm,seed)-body_slope(t-n,s.xyz,micro.x,id.y,palm,seed);
        slope=-0.50*vec2f(dx,dy);
        let blotch=local_field(q*0.14,seed+3.);
        let grain=local_field(q*1.43+p.z*0.34,seed+11.);
        let skin=local_field(q*0.48,seed-14.);
        let speck=local_field(q*0.69,seed-2.);
        let plate=micro.w;
        let pad=hand && palm;
        let fleck=smoothstep(0.28,0.41,speck)*smoothstep(0.,0.14,blotch);
        let mottle=camera.sculpt[3].z*(0.092*blotch+0.19*skin+0.41*grain);
        let warm=select(0.,1.,pad);
        let tone=mottle*vec3f(0.55,0.72,0.87)+warm*vec3f(0.13,0.054,0.07)
            -select(0.4,0.09,pad)*fleck*vec3f(0.72,1.,1.15)
            -micro.y*vec3f(0.44,0.56,0.59);
        let rim=select(0.,tissue_band(abs(s.w)-4.43,0.44),s.w<0.);
        let border=abs(s.w)-4.;
        let root=tissue_band(border-.83,.92);
        let flecks=local_field(q*vec2f(.91,.18),seed+41.);
        let nail=vec3f(.145,.275,.26)+.093*flecks+.038*skin
            +rim*vec3f(.40,.64,.56)-root*vec3f(.055,.13,.105);
        pigment=exp2(mix(tone,nail,plate)-micro.z*vec3f(0.32,0.54,0.56));
        if id.y>=4608u && p.z>80. {
            let chest=vec2f((abs(p.x)-119.)*1.09,p.y-1296.);
            let r=length(chest);
            let areola=1.-smoothstep(7.7,13.2,r+1.2*skin);
            let centre=tissue_band(r,3.6);
            let navel=tissue_band(p.x,6.)*tissue_band(p.y-1035.,5.6);
            let line=tissue_band(abs(p.x),16.)*tissue_band(p.y-1081.,112.);
            pigment*=exp2(areola*vec3f(-.17,-.53,-.47)+centre*vec3f(-.25,-.38,-.39)
                +navel*vec3f(-.48,-.67,-.70)-line*vec3f(.042,.077,.094));
        }
        if fine {
            let dorsal=select(1.,0.,pad);
            let vessel=select(foot_vessels(p),hand_vessels(p),hand)*dorsal;
            var blush=0.;
            if hand {
                let x=abs(p.x);
                for(var j=0u;j<4u;j+=1u){
                    let joint=RAYS[j];
                    let u=x-joint.x;
                    let distal=tissue_band(p.y-joint.y,7.);
                    let mid=tissue_band(p.y-joint.z,9.);
                    let root=tissue_band(p.y-joint.w,11.);
                    blush+=tissue_band(u,8.1)*(.54*distal+.83*mid+root);
                }
                blush+=tissue_band(x-311.,15.)*tissue_band(p.y-745.,12.);
            } else {
                blush=.58*tissue_band(p.z-174.+(abs(p.x)-89.)*.42,17.);
            }
            let folded=blush*(1.-plate)*(.63+.37*dorsal);
            let dry=.52*micro.z+.29*folded;
            let wear=local_field(q*.36+vec2f(skin,blotch)*2.3,seed+38.);
            let warm_skin=vec3f(.007,-.152,-.107)*folded;
            let cool_skin=vec3f(-.146,-.041,-.018)*vessel;
            pigment*=exp2(warm_skin+cool_skin+vec3f(.48*wear*(.39+dry))*(1.-plate));
        }
        if p.y < 102. {
            let toes=smoothstep(106.,176.,p.z);
            let roll=1.-smoothstep(0.,21.,p.y+2.6*blotch);
            let worn=tissue_band(p.y-3.+3.*blotch,8.1);
            let warm_pad=vec3f(.009,-.19,-.15)*toes;
            let edge=worn*vec3f(.096,.033,-.03)*(1.+.47*skin);
            pigment*=exp2((1.-plate)*(warm_pad+edge+roll*vec3f(-.21,-.24,-.31)));
        }
        let base=select(s.w,0.47,fine);
        rough=mix(base+0.16*grain+0.14*skin+0.06*speck+0.022*warm,0.34+0.08*skin,plate);
        rough=clamp(rough+0.084*micro.z,0.22,0.72);
    }
    let normal=normalize(vec3f(slope,1.));
    return vec2u(pack4x8unorm(vec4f(encode_srgb(0.5*pigment),rough)),
                 pack4x8unorm(vec4f(0.5+0.5*normal,1.)));
}
