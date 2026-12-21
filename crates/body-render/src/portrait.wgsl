// PSN511 rest-frame dimensions are in mm. All surfaces and guide centres
// sample the same continuous map before posing. Zero controls preserve the
// original vertex, including the packed normal or strand tangent.
struct PortraitVertex {
    position: vec3f,
    normal: vec3f,
}

// A smooth gate and its derivative. Falling ramps use reversed endpoints.
fn portrait_ramp(t: f32, start: f32, end: f32) -> vec2f {
    let u = clamp((t - start) / (end - start), 0., 1.);
    return vec2f(u*u*(3.-2.*u), 6.*u*(1.-u)/(end-start));
}

fn portrait_band(t: f32, a: f32, b: f32, c: f32, d: f32) -> vec2f {
    return portrait_ramp(t,a,b) - portrait_ramp(t,c,d);
}

// tools/assembly/thigh_restore.py fits the two nonzero Bernstein terms.
// The archived Blender rest coordinates are in mm, anterior is +Z here.
fn thigh_fit(position: vec3f, normal: vec3f, material: u32) -> PortraitVertex {
    let p = position*1000.;
    if p.y <= 508. || p.y >= 826. || p.z <= 35. || abs(p.x) >= 185. {
        return PortraitVertex(position,normal);
    }
    let lateral = portrait_ramp(abs(p.x),185.,155.);
    let anterior = portrait_ramp(p.z,35.,65.);
    let t = (p.y-508.)/318.;
    let u = 1.-t;
    let a = 56.*16.734285*t*t*u*u*u*u;
    let b = 28.*67.422452*t*t*t*t*t*u;
    let h = (a+b)*t*u;
    let dh = (a*(3.*u-5.*t)+b*(6.*u-2.*t))/318.;
    let gradient = vec3f(sign(p.x)*lateral.y*anterior.x*h,
                         lateral.x*anterior.x*dh,lateral.x*anterior.y*h);
    let offset = lateral.x*anterior.x*h*0.001;
    // Covectors use the inverse transpose. Fibre tangents follow the map.
    var n = normal-gradient*(normal.z/(1.+gradient.z));
    if material == 7u { n = normal+vec3f(0.,0.,dot(gradient,normal)); }
    return PortraitVertex(position+vec3f(0.,0.,offset),n*inverseSqrt(max(dot(n,n),1e-12)));
}

// Soft onset with a linear continuation.
fn portrait_slope(t: f32, start: f32, end: f32) -> vec2f {
    let d = clamp((t-start)/(end-start),0.,1.);
    return vec2f(d*(t-start-0.5*d*(end-start)),d);
}

// Value followed by the three partial derivatives of a separable field.
fn portrait_field(x: vec2f, y: vec2f, z: vec2f) -> vec4f {
    return x.xyxx * y.xxyx * z.xxxy;
}

// Shape controls face width, jaw width, chin length and cheekbones.
// Features control nose width, nose projection, brow height and eye spacing.
fn portrait(position: vec3f, normal: vec3f, material: u32,
            shape: vec4f, features: vec4f) -> PortraitVertex {
    let rest = PortraitVertex(position, normal);
    let extended = camera.viewport.w > 0.;
    if !extended && all(shape == vec4f(0.)) && all(features == vec4f(0.)) {
        return rest;
    }
    if position.y <= 1.440 || abs(position.x) >= 0.145 {
        return rest;
    }

    let side = sign(position.x);
    let x = abs(position.x)*1000.;
    let y = position.y*1000.;
    let z = position.z*1000.;
    let contour = clamp(shape, vec4f(-1.), vec4f(1.));
    let detail = clamp(features, vec4f(-1.), vec4f(1.));

    // Overall width. Keep a plateau across each globe and its lids. Most
    // of the change lies between the outer canthus and the temple.
    var dx = contour.x * portrait_field(
        0.85*portrait_ramp(x,0.,16.) + 7.45*portrait_ramp(x,46.,89.) - 8.3*portrait_ramp(x,97.,135.),
        portrait_band(y,1498.,1568.,1610.,1690.), portrait_ramp(z,-27.,65.));
    var dy = vec4f(0.);
    var dz = vec4f(0.);

    if y < 1586. {
        // Follow the jawline upward towards the ear. Its slope contributes
        // to the depth derivative as well as the vertical one.
        let tilt = 20.*portrait_ramp(z,29.,97.);
        var jaw = contour.y * portrait_field(portrait_band(x,29.,60.,97.,135.),
            portrait_band(y + tilt.x - 10.,1504.,1529.,1535.,1574.), portrait_ramp(z,41.,69.));
        jaw.w += tilt.y*jaw.z;

        let chin = contour.z * portrait_field(portrait_ramp(x,58.,18.),
            portrait_band(y,1472.,1497.,1502.,1525.), portrait_ramp(z,78.,104.));
        let cheek = contour.w * portrait_field(portrait_band(x,25.,46.,58.,83.),
            portrait_band(y,1530.,1560.,1562.,1586.), portrait_ramp(z,84.,109.));

        dx += 7.5*jaw + 2.7*cheek;
        dy += -6.8*chin + 0.8*cheek;
        dz += 2.*chin + 4.3*cheek;

        // Alar width peaks just above the nostrils.
        dx += (3.5*detail.x) * portrait_field(portrait_band(x,0.,18.,18.,43.),
            portrait_band(y,1543.,1558.,1565.,1579.), portrait_ramp(z,98.,112.));
    }
    // Shape the bridge continuously through the tip at (0.2,1564.2,143.8).
    if z > 93. && x < 20.5 {
        let tip = detail.y * portrait_field(portrait_ramp(x,20.5,3.),
            portrait_band(y,1548.,1563.,1589.,1614.),
            (portrait_slope(z,93.,113.) - portrait_slope(z,144.,150.))/41.);
        dy -= 1.5*tip;
        dz += 7.5*tip;
    }
    if y > 1558. && z > 45. {
        // The sclerae span y=1586.7..1609.1 mm across the gaze captures.
        // Translate each eye as one unit. The brow starts above the globe.
        dx += (3.8*detail.w) * portrait_field(portrait_band(x,0.,17.,57.,82.),
            portrait_band(y,1558.,1586.,1610.,1650.), portrait_band(z,45.,81.,120.,144.));
        dy += (3.8*detail.z) * portrait_field(portrait_band(x,0.,27.,51.,75.),
            portrait_band(y,1610.,1621.5,1622.,1654.), portrait_ramp(z,72.,100.));
    }

    // Regional basis in the rest frame of the T09 surface. Components are
    // displacements in mm and their derivatives in lateral, up, front order.
    if extended {
        let one = vec2f(1.,0.);
        let head = camera.regions[0];
        let forehead = camera.regions[1];
        let orbit = camera.regions[2];
        let nose = camera.regions[3];
        let mid = camera.regions[4];
        let lower = camera.regions[5];
        let mouth = camera.regions[6];
        let ear = camera.regions[7];
        let front = portrait_ramp(z,5.,89.);
        // Broad transitions keep the eye and lid on the same plateau.
        let proportion = camera.proportion;
        dy += 7.*proportion.x*portrait_field(one,portrait_band(y,1558.,1583.,1624.,1680.),portrait_ramp(z,20.,77.));
        dy -= 9.*proportion.y*portrait_field(one,portrait_band(y,1440.,1487.,1538.,1586.),front);
        dx += 6.*proportion.z*portrait_field(portrait_ramp(x,14.,57.),portrait_band(y,1450.,1505.,1522.,1576.),portrait_band(z,-15.,26.,68.,114.));
        dy -= 5.*proportion.w*portrait_field(portrait_ramp(x,56.,20.),portrait_band(y,1440.,1485.,1498.,1532.),front);
        let skull = portrait_ramp(y,1490.,1590.);
        let vault = portrait_ramp(y,1590.,1720.);
        dx += 10.*head.z*portrait_field(portrait_ramp(x,0.,115.),skull,portrait_ramp(z,115.,62.));
        dz -= 11.*head.w*portrait_field(one,skull,portrait_ramp(z,-5.,-100.));
        dy -= 11.*head.x*portrait_field(one,portrait_band(y,1440.,1490.,1503.,1586.),front);
        dz += 8.*head.y*portrait_field(one,portrait_band(y,1450.,1510.,1604.,1685.),front);
        dy += 10.*forehead.x*portrait_field(one,vault,one);
        dz += 9.*forehead.y*portrait_field(one,portrait_band(y,1610.,1665.,1690.,1740.),portrait_ramp(z,0.,98.));
        dx += 3.5*forehead.z*portrait_field(portrait_ramp(x,45.,80.),portrait_band(y,1570.,1620.,1639.,1690.),portrait_ramp(z,0.,55.));
        let brow = portrait_band(y,1609.,1619.,1626.,1654.);
        dz += 4.5*forehead.w*portrait_field(portrait_band(x,0.,18.,50.,75.),brow,portrait_ramp(z,64.,102.));
        dy += 2.6*orbit.w*portrait_field(portrait_band(x,26.,49.,52.,69.),brow,portrait_ramp(z,64.,102.));
        // Keep a plateau around the globes. Tilt turns both eyes about
        // their own centre, with opposite directions on the two sides.
        let eye = portrait_field(portrait_band(x,0.,17.,49.,71.),
            portrait_band(y,1562.,1585.,1610.,1634.),portrait_ramp(z,54.,81.));
        dy += (4.5*orbit.x)*eye;
        dz += (5.*orbit.y)*eye;
        let angle = 0.135*orbit.z;
        dx -= angle*((y-1598.)*eye+vec4f(0.,0.,eye.x,0.));
        dy += angle*((x-32.)*eye+vec4f(0.,eye.x,0.,0.));
        // Map the socket around its own centre, carrying neighbouring
        // surfaces together. Smooth falloff avoids a seam at the orbital rim.
        let form = camera.contours;
        let socket = portrait_field(portrait_band(x,5.,19.,46.,64.),
            portrait_band(y,1572.,1590.,1606.,1625.),portrait_ramp(z,69.,94.));
        dy += 0.22*form.x*((y-1598.)*socket+vec4f(0.,0.,socket.x,0.));
        dx += 0.13*form.x*((x-32.)*socket+vec4f(0.,socket.x,0.,0.));
        dx += 2.2*form.y*portrait_field(portrait_band(x,0.,8.,9.,20.),
            portrait_band(y,1548.,1559.,1568.,1581.),portrait_ramp(z,110.,130.));
        dy += 0.24*form.z*((y-1538.)*portrait_field(portrait_ramp(x,29.,13.),
            portrait_band(y,1516.,1531.,1544.,1556.),portrait_ramp(z,85.,113.))
            + vec4f(0.,0.,portrait_ramp(x,29.,13.).x*portrait_band(y,1516.,1531.,1544.,1556.).x*portrait_ramp(z,85.,113.).x,0.));
        dx += 7.*form.w*portrait_field(portrait_ramp(x,12.,57.),
            portrait_band(y,1454.,1500.,1518.,1578.),portrait_ramp(z,6.,74.));
        let bridge = portrait_band(y,1562.,1580.,1593.,1611.);
        dx += 2.8*nose.x*portrait_field(portrait_band(x,0.,10.,10.,23.),bridge,portrait_ramp(z,90.,114.));
        dz += 4.*nose.y*portrait_field(portrait_ramp(x,19.,3.),bridge,portrait_ramp(z,90.,116.));
        dy -= 4.*nose.z*portrait_field(portrait_ramp(x,30.,13.),portrait_band(y,1533.,1556.,1568.,1601.),portrait_ramp(z,88.,122.));
        dy += 2.5*nose.w*portrait_field(portrait_ramp(x,20.,5.),portrait_band(y,1545.,1559.,1568.,1588.),portrait_ramp(z,121.,140.));
        let cheekfield = portrait_field(portrait_band(x,17.,40.,51.,79.),
            portrait_band(y,1512.,1538.,1555.,1587.),portrait_ramp(z,48.,100.));
        dx += 4.5*mid.x*cheekfield;
        dz += 5.*mid.x*cheekfield;
        dy += 5.*mid.y*cheekfield;
        let jawfield = portrait_field(portrait_band(x,18.,49.,64.,90.),
            portrait_band(y,1470.,1512.,1528.,1572.),portrait_band(z,2.,36.,67.,108.));
        dy += 8.*mid.z*jawfield;
        dz += 6.*mid.w*jawfield;
        let chinfield = portrait_band(y,1468.,1499.,1510.,1530.);
        dx += 4.5*lower.x*portrait_field(portrait_band(x,0.,23.,28.,49.),chinfield,portrait_ramp(z,64.,101.));
        dz += 7.*lower.y*portrait_field(portrait_ramp(x,45.,16.),chinfield,portrait_ramp(z,60.,105.));
        let lips = portrait_band(y,1510.,1528.,1542.,1557.);
        let oral = portrait_ramp(z,89.,115.);
        dx += 4.*lower.z*portrait_field(portrait_band(x,0.,23.,26.,51.),lips,oral);
        dy += 3.*lower.w*portrait_field(portrait_ramp(x,48.,23.),lips,oral);
        let lipx = portrait_ramp(x,29.,8.);
        dz += 1.4*mouth.x*portrait_field(lipx,portrait_band(y,1533.,1539.,1542.,1551.),oral);
        dz += 1.4*mouth.y*portrait_field(lipx,portrait_band(y,1518.,1528.,1530.,1536.),oral);
        dy += 1.6*mouth.z*portrait_field(portrait_band(x,6.,22.,26.,41.),lips,oral);
        dz += 4.*mouth.w*portrait_field(portrait_ramp(x,45.,22.),lips,portrait_ramp(z,76.,115.));
        // Local fields use the undeformed scan coordinates. Both sides of a
        // contact and attached fibres receive the same spatial displacement.
        let lids = camera.sculpt[0];
        let profile = camera.sculpt[1];
        let contours = camera.sculpt[2];
        let ageing = camera.sculpt[3].x;
        let orbital = portrait_band(x,12.,25.,40.,54.);
        let lidplane = portrait_ramp(z,76.,99.);
        let upper = portrait_field(orbital,portrait_band(y,1597.,1602.,1605.,1615.),lidplane);
        let under = portrait_field(orbital,portrait_band(y,1580.,1590.,1594.,1599.),lidplane);
        dy += 1.45*lids.x*upper - 1.1*lids.y*under;
        let hood = portrait_field(orbital,portrait_band(y,1601.,1608.,1612.,1625.),lidplane);
        dy -= (1.55*lids.z+0.75*ageing)*hood;
        dz += (1.35*lids.z+0.6*ageing)*hood+0.85*ageing*under;
        dx += 2.15*lids.w*portrait_field(portrait_band(x,34.,46.,49.,66.),
            portrait_band(y,1585.,1595.,1603.,1616.),lidplane);

        dz += 3.1*profile.x*portrait_field(portrait_ramp(x,15.,3.),
            portrait_band(y,1563.,1575.,1581.,1596.),portrait_ramp(z,103.,121.));
        dx += 2.1*profile.y*portrait_field(portrait_band(x,5.,14.,17.,29.),
            portrait_band(y,1549.,1556.,1560.,1569.),portrait_ramp(z,102.,119.));
        let tipfield = portrait_field(portrait_ramp(x,18.,6.),
            portrait_band(y,1549.,1558.,1568.,1582.),portrait_ramp(z,118.,135.));
        dy += 0.14*profile.z*((z-128.)*tipfield+vec4f(0.,0.,0.,tipfield.x));
        dz -= 0.14*profile.z*((y-1566.)*tipfield+vec4f(0.,0.,tipfield.x,0.));

        dz -= 1.25*profile.w*portrait_field(portrait_ramp(x,6.,0.),
            portrait_band(y,1540.,1546.,1549.,1555.),oral);
        dy += 1.22*contours.x*portrait_field(portrait_band(x,0.,5.,7.,14.),
            portrait_band(y,1537.,1543.,1546.,1551.),oral);
        dz -= 2.3*contours.y*portrait_field(portrait_band(x,10.,20.,24.,37.),lips,oral);
        dz += 5.*contours.z*portrait_field(portrait_ramp(x,74.,34.),
            portrait_band(y,1618.,1650.,1660.,1708.),portrait_ramp(z,23.,78.));
        dz += 4.4*contours.w*portrait_field(portrait_ramp(x,36.,67.),
            portrait_band(y,1582.,1619.,1648.,1683.),portrait_ramp(z,4.,55.));

        // The age control is an appearance weight, independent of chronology.
        let cheek_pad = portrait_field(portrait_band(x,16.,33.,49.,69.),
            portrait_band(y,1510.,1547.,1569.,1589.),portrait_ramp(z,42.,90.));
        dy -= 3.6*ageing*cheek_pad;
        dz -= 2.1*ageing*cheek_pad;
        dx += 2.2*ageing*portrait_field(portrait_band(x,19.,40.,57.,76.),
            portrait_band(y,1480.,1504.,1515.,1544.),portrait_ramp(z,20.,77.));
        dy -= 1.45*ageing*portrait_field(portrait_band(x,8.,21.,28.,39.),lips,oral);
        let pinna = portrait_field(portrait_ramp(x,65.,88.),portrait_band(y,1540.,1570.,1620.,1650.),portrait_band(z,-41.,-8.,21.,56.));
        dx += 5.*ear.x*pinna;
        dy += (5.*ear.z+0.15*ear.y*(y-1597.))*pinna+vec4f(0.,0.,0.15*ear.y*pinna.x,0.);
        dz += 6.*ear.w*pinna;
    }

    if all(abs(dx) + abs(dy) + abs(dz) == vec4f(0.)) {
        return rest;
    }

    // Jacobian rows in world coordinates. The cofactor acts on surface
    // normals, while each fibre's direction follows the forward map.
    let rx = vec3f(1.+dx.y, side*dx.z, side*dx.w);
    let ry = vec3f(side*dy.y, 1.+dy.z, dy.w);
    let rz = vec3f(side*dz.y, dz.z, 1.+dz.w);
    var n: vec3f;
    if material == 7u {
        n = normal * mat3x3f(rx,ry,rz);
    } else {
        n = normal * mat3x3f(cross(ry,rz),cross(rz,rx),cross(rx,ry));
    }
    let offset = vec3f(side*dx.x, dy.x, dz.x) * 0.001;
    return PortraitVertex(position + offset, n*inverseSqrt(max(dot(n,n),1e-12)));
}
