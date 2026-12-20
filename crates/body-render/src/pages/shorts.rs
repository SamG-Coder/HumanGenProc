//! Opaque training shorts fitted to the surviving boundaries of the pinned skin.
//! The ease, seams and folds are garment design parameters in metres.
use super::{Batch, vertex};
use glam::Vec3;
use human_assembly::{Assembly, Mesh};
use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::PI;

const SIDES: usize = 96;
const ROWS: usize = 64;

// Interior edges occur twice. XOR of the two endpoints opposite each
// vertex cancels on the interior, leaving only open boundary neighbours.
fn boundaries(skin: &Mesh) -> BTreeMap<u32, Vec<u32>> {
    let mut marks = vec![0; skin.vertices.len()];
    for &[a, b, c] in &skin.triangles {
        marks[a as usize] ^= b ^ c;
        marks[b as usize] ^= a ^ c;
        marks[c as usize] ^= a ^ b;
    }
    let mut links = BTreeMap::<u32, Vec<u32>>::new();
    for face in &skin.triangles {
        for &i in face {
            if marks[i as usize] == 0 {
                continue;
            }
            for &j in face {
                if i != j && marks[j as usize] != 0 {
                    links.entry(i).or_default().push(j);
                }
            }
        }
    }
    links
}

fn rim(
    skin: &Mesh,
    links: &BTreeMap<u32, Vec<u32>>,
    seed: u32,
    count: usize,
) -> Result<(Vec3, Vec3), String> {
    // Stable vertex IDs distinguish the legs even when they cross in a pose.
    let mut ids = BTreeSet::new();
    let mut todo = vec![seed];
    while let Some(i) = todo.pop() {
        if ids.insert(i) {
            todo.extend(links.get(&i).ok_or("Missing clothing edge")?);
        }
    }
    if ids.len() != count {
        return Err("Unsupported clothing boundary".into());
    }
    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = -low;
    for id in ids {
        let p = Vec3::from(skin.vertices[id as usize]);
        low = low.min(p);
        high = high.max(p);
    }
    Ok((low, high))
}

pub(super) fn build(
    batch: &mut Batch,
    body: &Assembly,
    lo: [f32; 3],
    hi: [f32; 3],
) -> Result<(), String> {
    let skin = body
        .meshes
        .iter()
        .find(|m| m.layer.starts_with("T09"))
        .ok_or("Missing garment fit")?;
    if skin.vertices.len() != 134709 {
        return Err("Unknown garment topology".into());
    }
    let links = boundaries(skin);
    let (low, high) = rim(skin, &links, 8068, 214)?;
    // The cut slopes down in front. Refit the belt to the skin above
    // that rim so the abdomen cannot show through the elastic.
    let mut waist = (low + high) * 0.5;
    let top = high.y + 0.009;
    let hip = Vec3::new((hi[0] - lo[0]) * 0.5, 0., (hi[2] - lo[2]) * 0.5);
    let mut belt = (high - low) * 0.5 + Vec3::new(0.012, 0., 0.017);
    let near_belt = skin.vertices[8..]
        .iter()
        .copied()
        .map(Vec3::from)
        .filter(|p| {
            p.y > top - 0.030
                && p.y < top + 0.006
                && (p.x - waist.x).abs() < belt.x
                && (p.z - waist.z).abs() < belt.z + 0.010
        });
    let front = near_belt.clone().map(|p| p.z).fold(high.z, f32::max);
    let lift = (front - high.z) * 0.5;
    let mut scale = 1.0_f32;
    for p in near_belt {
        let x = (p.x - waist.x) / belt.x;
        let z = (p.z - waist.z - lift) / (belt.z + lift);
        scale = scale.max(x.hypot(z) + 0.033);
    }
    waist.z += lift;
    belt.z += lift;
    belt *= scale;
    for (seed, count, sign) in [(8263, 97, -1.), (24898, 102, 1.)] {
        let (a, b) = rim(skin, &links, seed, count)?;
        let thigh = (a + b) * 0.5;
        let leg = (b - a) * 0.5 + Vec3::new(0.009, 0., 0.012);
        let bottom = a.y - 0.009;
        if !(0.28..0.52).contains(&(top - bottom)) {
            return Err("Invalid shorts length".into());
        }
        let mut pos = Vec::new();
        let mut colours = Vec::new();
        let mut tris = Vec::new();
        for j in 0..=ROWS {
            let t = j as f32 / ROWS as f32;
            // Cuffs follow each thigh independently. From the seat upwards
            // both halves share the exact same ring heights and seam.
            let y = top - (1. - t) * 0.36 + (bottom - top + 0.36) * (1. - 2. * t).max(0.).powi(2);
            let blend = ((y - (top - 0.265)) / 0.119).clamp(0., 1.);
            let join = blend * blend * (3. - 2. * blend);
            let taper = ((t - 0.54) / 0.4).clamp(0., 1.);
            let r = hip.lerp(belt, taper * taper * (3. - 2. * taper));
            for i in 0..SIDES {
                let theta = i as f32 * 2. * PI / SIDES as f32;
                let (sin, cos) = theta.sin_cos();
                let fold =
                    (theta * 10. + t * 1.8).sin() * 0.002 + (theta * 17. - t * 3.).sin() * 0.001;
                let edge = if matches!(j, 1 | 3 | 58 | 63) {
                    0.002
                } else {
                    0.
                };
                let ease = fold + edge;
                let x = thigh.x + sign * sin * (leg.x + ease + t * 0.025);
                let z = thigh.z + cos * (leg.z + ease + t * 0.055);
                // Each half closes at the inseam. The inner wall is flat at
                // the waist so the two closed volumes meet down the centre.
                let outer = if i == 0 || i >= SIDES / 2 { 0. } else { sin };
                let u = waist.x + sign * outer * (r.x + ease);
                let v = waist.z + cos * (r.z + ease * outer);
                pos.push(Vec3::new(x, y, z).lerp(Vec3::new(u, y, v), join));
                let colour = match (j, i) {
                    (0..=2 | 58.., _) => [8, 11, 13, 10],
                    (3 | 57, _) => [17, 21, 24, 10],
                    (_, 23..=25) => [23, 29, 31, 10],
                    _ => [13, 17, 20, 10],
                };
                colours.push(colour);
                if j > 0 {
                    let a = (j - 1) * SIDES + i;
                    let b = (j - 1) * SIDES + (i + 1) % SIDES;
                    tris.extend([[a, b, a + SIDES], [b, b + SIDES, a + SIDES]]);
                }
            }
        }
        for j in [0, ROWS] {
            let start = j * SIDES;
            let center = pos.len();
            pos.push(pos[start..start + SIDES].iter().sum::<Vec3>() / SIDES as f32);
            colours.push([6, 8, 10, 10]);
            for i in 0..SIDES {
                let a = start + i;
                let b = start + (i + 1) % SIDES;
                tris.push(if j == 0 {
                    [center, b, a]
                } else {
                    [center, a, b]
                });
            }
        }
        let base = batch.vertices.len() as u32;
        let mut normals = vec![Vec3::ZERO; pos.len()];
        for mut face in tris {
            if sign < 0. {
                face.swap(1, 2)
            }
            let [a, b, c] = face.map(|i| pos[i]);
            let normal = (b - a).cross(c - a);
            for i in face {
                normals[i] += normal;
                batch.indices.push(base + i as u32);
            }
        }
        for ((p, n), colour) in pos.into_iter().zip(normals).zip(colours) {
            batch.vertices.push(vertex(
                p.to_array(),
                n.normalize_or_zero(),
                colour,
                [210, 0, 0, 0],
            ));
        }
    }
    Ok(())
}
