// Standing rest alignment in the donor's registered mm frame. Preserve the
// heel, toe contacts and head. Garment and guide roots use the same field.
fn rest_balance(p: vec3f) -> vec3f {
    let x = abs(p.x);
    let y = p.y;
    let z = p.z;
    var shift = vec3f(0.);
    if y>92. && y<726. && x<193. {
        let extent = smoothstep(92.,241.,y)*(1.-smoothstep(558.,710.,y));
        let leg = 1.-smoothstep(165.,193.,x);
        // A knee standing ahead of the ankle in the rest draw gives the
        // upper leg a straight, steep return. Carry the back of the knee
        // through to both heads of the calf. Keep the tibial crest.
        let shaft = 12.6 + 4.4*tissue_band(y-413.,99.);
        let calf = tissue_band(y-364.,88.);
        let front = smoothstep(15.,75.,z);
        let back = 1.-smoothstep(-60.,-16.,z);
        let shin = tissue_band(x-81.,11.)*tissue_band(y-332.,128.);
        shift.z = extent*leg*(-shaft + calf*(3.8*back-6.4*front) + 1.4*shin*front);
        shift.x = sign(p.x)*extent*leg*(1.6*tissue_band(y-499.,56.)
            - 2.3*calf*clamp((x-94.)/65.,-1.,1.));
        // Broaden the quadriceps above the patella without broadening the
        // medial knee or bowing the centre of the shank.
        let quad = smoothstep(507.,616.,y)*(1.-smoothstep(647.,726.,y));
        let knee = tissue_band(y-573.,51.)*tissue_band(x-51.,24.);
        let lateral = tissue_band(y-617.,69.)*tissue_band(x-140.,31.);
        shift.z += leg*front*(16.1*quad+3.1*knee+2.9*lateral);
    }
    if y>723. && y<1490. && x<192. {
        let core = 1.-smoothstep(131.,192.,x);
        let end = smoothstep(723.,830.,y)*(1.-smoothstep(1410.,1490.,y));
        let front = smoothstep(57.,137.,z);
        let back = 1.-smoothstep(-137.,-57.,z);
        // Blend the lower scapular and lumbar planes over several ribs.
        // Preserve the hollows either side of the spine.
        let ribs = 13.2*tissue_band(y-1300.,117.);
        let lumbar = -7.2*tissue_band(y-1128.,59.);
        let pelvis = 17.4*tissue_band(y-931.,105.);
        let upper = -11.4*tissue_band(y-1393.,72.);
        let chest = 3.6*tissue_band(y-1285.,42.) - 6.1*tissue_band(y-1221.,63.);
        let belly = 6.1*tissue_band(y-1044.,56.) - 7.1*tissue_band(y-957.,43.);
        shift.z += core*end*(front*(upper+chest+belly) + back*(ribs+lumbar+pelvis));
    }
    return shift;
}
