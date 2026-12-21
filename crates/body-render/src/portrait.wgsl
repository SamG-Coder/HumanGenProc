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
    if all(shape == vec4f(0.)) && all(features == vec4f(0.)) {
        return rest;
    }
    if position.y <= 1.472 || position.y >= 1.690 ||
        position.z <= -0.027 || abs(position.x) >= 0.135 {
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
