//! Reorient only inverted subcutaneous offsets at collapsed skin edges.
//! This is a display correction. The captured positions, topology, skin,
//! composition digest and all export inputs stay immutable.
use glam::Vec3;
use human_assembly::{Assembly, Mesh};

const COUNT: usize = 133_099;
const OUTER: usize = 265_461;
const DEPTH: f32 = 0.0014;
const TOLERANCE: f32 = 0.000_000_5;
type Point = [f32; 3];

pub(crate) struct Contact {
    outer: usize,
    skin: usize,
    neighbours: Vec<([usize; 3], f32)>,
}

fn area([a, b, c]: [Vec3; 3]) -> Vec3 {
    (b - a).cross(c - a)
}

// Infer the same ordered correspondence as the editable recipe. The
// support points at the lids are absent from the fat shell. Do not assign
// a nearest point across the opening or assume the same vertex numbers.
fn anchors(skin: &[Point], fat: &[Point]) -> Result<Vec<usize>, String> {
    let mut ids = Vec::with_capacity(COUNT);
    for (i, &p) in skin.iter().enumerate() {
        let Some(&q) = fat.get(ids.len()) else { break };
        if (Vec3::from(p).distance(Vec3::from(q)) - DEPTH).abs() <= TOLERANCE {
            ids.push(i);
        }
    }
    if ids.len() != COUNT {
        return Err("Incomplete skin contact correspondence".into());
    }
    Ok(ids)
}

pub(crate) fn bind(body: &Assembly) -> Result<Vec<Contact>, String> {
    let fat = body.meshes.get(57).ok_or("Missing fat surface")?;
    let skin = &body
        .meshes
        .get(1652)
        .ok_or("Missing skin surface")?
        .vertices;
    if skin.len() != 134_709 || fat.vertices.len() != 2 * COUNT {
        return Err("Wrong contact mesh sizes".into());
    }
    let outer = fat
        .vertices
        .get(..COUNT)
        .ok_or("Incomplete adipose shell")?;
    let triangles = fat
        .triangles
        .get(..OUTER)
        .ok_or("Incomplete outer shell topology")?;
    let ids = anchors(skin, outer)?;
    let point = |i: usize| Vec3::from(skin[ids[i]]);
    let mut short = vec![false; COUNT];
    let mut normals = vec![Vec3::ZERO; COUNT];
    for face in triangles {
        let indices = face.map(|id| id as usize);
        if indices.iter().any(|&i| i >= COUNT) {
            return Err("Invalid contact face".into());
        }
        let p = indices.map(point);
        let normal = area(p);
        for k in 0..3 {
            let j = (k + 1) % 3;
            normals[indices[k]] += normal;
            // At a tenth of the offset depth a short edge alone cannot
            // reliably establish the direction of the extrusion.
            if p[k].distance_squared(p[j]) < (DEPTH * 0.1).powi(2) {
                short[indices[k]] = true;
                short[indices[j]] = true;
            }
        }
    }
    let mut adjacent = vec![Vec3::ZERO; COUNT];
    for face in triangles {
        let [a, b, c] = face.map(|i| i as usize);
        for [i, j, k] in [[a, b, c], [b, c, a], [c, a, b]] {
            if short[i] {
                adjacent[i] += normals[j] + normals[k];
            }
        }
    }
    // Only reversed directions qualify. Discard fitting boxes and reject
    // unbounded repairs if the topology no longer describes this revision.
    let suspects =
        (8..COUNT).filter(|&i| short[i] && adjacent[i].dot(point(i) - Vec3::from(outer[i])) < 0.);
    let mut result = Vec::new();
    for id in suspects {
        if result.len() >= 2 {
            return Err("Unexpected inverted shell offsets".into());
        }
        // Cache just the neighbouring area stencil. Each subsequent edit
        // derives the direction anew from the current three-dimensional skin.
        let mut weights = vec![0u32; COUNT];
        for face in triangles.iter().filter(|f| f.contains(&(id as u32))) {
            for &j in face {
                if j as usize != id {
                    weights[j as usize] += 1;
                }
            }
        }
        let mut neighbours = Vec::new();
        for face in triangles {
            let indices = face.map(|i| i as usize);
            let weight: u32 = indices.iter().map(|&i| weights[i]).sum();
            if weight > 0 {
                neighbours.push((indices.map(|i| ids[i]), weight as f32));
            }
        }
        result.push(Contact {
            outer: id,
            skin: ids[id],
            neighbours,
        });
    }
    if result.len() != 2 {
        return Err("Wrong contact inventory for the pinned assembly".into());
    }
    Ok(result)
}

pub(super) fn project(
    contacts: &[Contact],
    fat: &Mesh,
    skin: &[Point],
) -> Result<Vec<Point>, String> {
    if fat.vertices.len() != 2 * COUNT || skin.len() != 134_709 {
        return Err("Invalid contact surface sizes".into());
    }
    let mut points = fat.vertices.clone();
    for c in contacts {
        let x = Vec3::from(skin[c.skin]);
        let a = Vec3::from(points[c.outer]);
        let b = Vec3::from(points[c.outer + COUNT]);
        let sum: Vec3 = c
            .neighbours
            .iter()
            .map(|(face, w)| area(face.map(|i| Vec3::from(skin[i]))) * *w)
            .sum();
        let n = sum.try_normalize().ok_or("Degenerate contact stencil")?;
        if n.dot(x - a) < 0. {
            // Preserve the individual segment lengths of both layers.
            let surface = x - n * x.distance(a);
            points[c.outer] = surface.to_array();
            points[c.outer + COUNT] = (surface - n * a.distance(b)).to_array();
        }
    }
    Ok(points)
}

// The contact mapping gives T09 ids for both shells. T02 uses a single
// polygon slot, so iterate faces in the same order as prepare(). The
// draw emits 266,192 unique source ids (six loose vertices are unused).
pub(super) fn stamp_skin_ids(body: &Assembly, batch: &mut super::Batch) -> Result<(), String> {
    let fat = &body.meshes[57];
    let skin = &body.meshes[1652];
    if fat.vertices.len() != 2 * COUNT
        || skin.vertices.len() != 134_709
        || !fat.material_slots.windows(2).all(|pair| pair[0] == pair[1])
    {
        return Err("Changed T02 walk binding".into());
    }
    let ids = anchors(&skin.vertices, &fat.vertices[..COUNT])?;
    let mut seen = vec![false; 2 * COUNT];
    let mut output = batch.vertices.iter_mut();
    for &index in fat.triangles.iter().flatten() {
        let i = index as usize;
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        let vertex = output.next().ok_or("Short T02 page")?;
        if i % COUNT < 8 {
            continue;
        } // untouched fitting helpers
        let id = ids[i % COUNT] as u32;
        let [a, b, hi, _] = id.to_le_bytes();
        // T02 uses normal.xyz and params.rg only. Store the 18-bit
        // source id in normal.w (0..2 snorm8) and params.ba (unorm8).
        let mut n = vertex[3].to_ne_bytes();
        let mut params = vertex[5].to_ne_bytes();
        n[3] = hi;
        params[2] = a;
        params[3] = b;
        vertex[3] = u32::from_ne_bytes(n);
        vertex[5] = u32::from_ne_bytes(params);
    }
    if output.next().is_some() {
        return Err("Long T02 page".into());
    }
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
