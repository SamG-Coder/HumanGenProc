//! A short, closed alternative for the protected fitting shell.
//! Start with the evaluated garment, preserving its waist, gusset and
//! caps. Continue only the two visible leg boundaries to meet the cuffs.
//! No hidden skin positions or textures are recovered by this operation.
use super::Draw;
use glam::{Vec2, Vec3, Vec3Swizzles};
use std::collections::BTreeMap;

const AROUND: usize = 92;
const ROWS: usize = 30;
const LEG: usize = ROWS * AROUND;
const CUT: usize = 24 * AROUND;
const CAPS: usize = 12479;
const STEPS: usize = 26;

type Vertex = [f32; 12];
fn position(v: &Vertex) -> Vec3 {
    Vec3::from_slice(v)
}
fn smooth(a: f32, b: f32, t: f32) -> f32 {
    let w = ((t - a) / (b - a)).clamp(0., 1.);
    w * w * (3. - 2. * w)
}

pub(super) struct Fit {
    pub liner: Draw,
    rims: [Vec<Vec3>; 2],
}

impl Fit {
    pub fn cut(mut draw: Draw, delta: f32) -> Result<Self, String> {
        if draw.vertices.len() != CAPS + 5
            || draw.indices.len() != 24960 * 3
            || draw.vertices.iter().any(|v| v[3] != 10.)
        {
            return Err("Unexpected fitted garment topology".into());
        }
        let height = |y| human_life::height::map_height(y, delta);
        for v in &mut draw.vertices[..CAPS] {
            let [x, y, z, ..] = *v;
            let outer = smooth(0.036, 0.179, x.abs());
            let hip = 1. - smooth(height(0.872), height(0.95), y);
            // Turn the hem up the outer thigh, retaining the inseam.
            v[1] += 0.027 * outer * (1. - smooth(height(0.725), height(0.86), y));
            v[0] -= x.signum()
                * outer
                * hip
                * (0.0005 + 0.006 * smooth(height(0.725), height(0.819), y));
            // Ease the cuff at the quadriceps. The seat returns inward
            // below the full hip instead of following the longest radius.
            let seat = 1. - smooth(-0.162, -0.09, z);
            let ease = smooth(height(0.736), height(0.81), y);
            v[2] -= z * (0.006 + ease * (0.048 + 0.02 * seat)) * hip;
            let lower = smooth(height(0.718), height(0.761), y)
                * (1. - smooth(height(0.771), height(0.862), y));
            v[2] += seat * (0.0115 * lower + 0.005 * smooth(height(0.931), height(0.983), y));
            v[1] += (seat * 0.012 - 0.007 * smooth(0.08, 0.14, z))
                * smooth(height(0.83), height(0.97), y);
            // Neutral opaque lining behind the independently cut garment.
            v[8..12].copy_from_slice(&[0.35, 0.283, 0.188, 0.82]);
        }
        let rims = std::array::from_fn(|leg| {
            let a = leg * LEG + CUT;
            draw.vertices[a..a + AROUND]
                .iter()
                .map(position)
                .collect::<Vec<_>>()
        });
        for (leg, rim) in rims.iter().enumerate() {
            let centre = rim.iter().sum::<Vec3>() / AROUND as f32;
            for v in &mut draw.vertices[CAPS + 2 * leg..CAPS + 2 * leg + 2] {
                v[..3].copy_from_slice(&centre.to_array());
                v[8..12].copy_from_slice(&[0.24, 0.205, 0.163, 0.9]);
            }
        }
        let mut remap = vec![None; draw.vertices.len()];
        let mut kept = Vec::with_capacity(draw.vertices.len() - 2 * CUT);
        for (i, &v) in draw.vertices.iter().enumerate() {
            if i < 2 * LEG && i % LEG < CUT {
                continue;
            }
            remap[i] = Some(kept.len() as u32);
            kept.push(v);
        }
        let mut faces = Vec::new();
        for face in draw.indices.chunks_exact(3) {
            let mut ix = [face[0], face[1], face[2]].map(|i| i as usize);
            if (CAPS..CAPS + 4).contains(&ix[0]) {
                ix[1] += CUT;
                ix[2] += CUT;
            }
            if let [Some(a), Some(b), Some(c)] = ix.map(|i| remap[i]) {
                faces.extend([a, b, c]);
            }
        }
        if faces.len() != draw.indices.len() - 12 * CUT {
            return Err("Incomplete short garment shell".into());
        }
        draw.indices = faces;
        draw.vertices = kept;
        let normals = normals(&draw, 0, 0);
        for (v, n) in draw.vertices.iter_mut().zip(normals) {
            v[4..7].copy_from_slice(&n.to_array());
        }
        Ok(Self { liner: draw, rims })
    }

    pub fn extend_legs(&self, draw: &mut Draw) -> Result<(), String> {
        let first = draw.vertices.len();
        let start = draw.indices.len();
        let mut boundary = [BTreeMap::new(), BTreeMap::new()];
        for tri in draw.indices.chunks_exact(3) {
            for k in 0..3 {
                let i = tri[k];
                let j = tri[(k + 1) % 3];
                let [a, b] = [i, j].map(|idx| {
                    let [x, y, z, ..] = draw.registered[idx as usize];
                    Vec3::from_array([x, y, z].map(f32::from_bits))
                });
                if !(0.541..0.671).contains(&a.y)
                    || !(0.541..0.671).contains(&b.y)
                    || a.x * b.x <= 0.
                {
                    continue;
                }
                let edges = &mut boundary[usize::from(a.x > 0.)];
                if edges.remove(&(j, i)).is_none() {
                    edges.insert((i, j), ());
                }
            }
        }
        for (rim, edges) in self.rims.iter().zip(boundary) {
            let mut edges: BTreeMap<_, _> = edges.into_keys().collect();
            if !(64..=180).contains(&edges.len()) || edges.values().any(|j| !edges.contains_key(j))
            {
                return Err("Expected two complete covered thigh contours".into());
            }
            let centre = edges
                .keys()
                .map(|&i| position(&draw.vertices[i as usize]).xz())
                .sum::<Vec2>()
                / edges.len() as f32;
            round_return(draw, &mut edges, centre)?;
            let mut columns = BTreeMap::new();
            for &i in edges.keys() {
                let source = draw.vertices[i as usize];
                let raw = draw.registered[i as usize];
                let p = position(&source);
                let end = under_hem(p, centre, rim).ok_or("Cuff does not surround the leg")?;
                let shift = end - p;
                let dir = (p.xz() - centre).normalize();
                let n = Vec3::from_slice(&source[4..]);
                let slope = (-n.y / n.xz().dot(dir).max(0.5)).clamp(-0.11, 0.48);
                let target = (end.xz() - p.xz()).dot(dir);
                let mut column = [i; STEPS + 1];
                for (k, id) in column.iter_mut().enumerate().skip(1) {
                    let t = k as f32 / STEPS as f32;
                    let bend =
                        t * (1. - t) * ((1. - t) * (slope * shift.y - target) + t * 0.32 * target);
                    let q = p + t * shift + bend * Vec3::new(dir.x, 0., dir.y);
                    let mut v = source;
                    v[..3].copy_from_slice(&q.to_array());
                    let mut point = raw;
                    for axis in 0..3 {
                        point[axis] = (f32::from_bits(raw[axis]) + q[axis] - p[axis]).to_bits();
                    }
                    *id = draw.vertices.len() as u32;
                    draw.vertices.push(v);
                    draw.registered.push(point);
                }
                columns.insert(i, column);
            }
            for (a, b) in edges {
                let (a, b) = (&columns[&a], &columns[&b]);
                for i in 0..STEPS {
                    draw.indices
                        .extend([b[i], a[i], a[i + 1], a[i + 1], b[i + 1], b[i]]);
                }
            }
        }
        let normals = normals(draw, first, start);
        for (v, n) in draw.vertices[first..].iter_mut().zip(normals) {
            v[4..7].copy_from_slice(&n.to_array());
        }
        Ok(())
    }
}

// The last open row is jagged in height. Extending every vertex straight
// upward would fold a few overhanging edges back onto themselves. Fill
// only the outward-facing pockets, retaining every source vertex and face.
fn round_return(
    draw: &mut Draw,
    edges: &mut BTreeMap<u32, u32>,
    centre: Vec2,
) -> Result<(), String> {
    let v = &draw.vertices;
    let radial = |i: u32| position(&v[i as usize]).xz() - centre;
    let facing = |indices: [u32; 3]| {
        let corners = indices.map(|i| &v[i as usize]);
        let [a, b, c] = corners.map(position);
        let n = corners
            .iter()
            .map(|v| Vec3::from_slice(&v[4..]))
            .sum::<Vec3>();
        (b - a)
            .cross(c - a)
            .normalize_or_zero()
            .dot(n.normalize_or_zero())
    };
    for _ in 0..24 {
        let Some((&a, &b)) = edges
            .iter()
            .find(|&(&a, &b)| radial(a).perp_dot(radial(b)) < 0.000070)
        else {
            return Ok(());
        };
        let before = edges
            .iter()
            .find(|&(_, &j)| j == a)
            .ok_or("Open thigh return")?
            .0
            .to_owned();
        let after = edges[&b];
        let first = [a, before, b];
        let second = [b, a, after];
        let face = if facing(first) > facing(second) {
            first
        } else {
            second
        };
        if facing(face) < 0.65 {
            return Err("Cannot close leg boundary without folding".into());
        }
        edges.remove(&face[0]);
        edges.insert(face[1], face[2]);
        draw.indices.extend(face);
    }
    Err("Invalid thigh contour".into())
}

fn under_hem(p: Vec3, centre: Vec2, rim: &[Vec3]) -> Option<Vec3> {
    let ray = (p.xz() - centre).try_normalize()?;
    for (&a, &b) in rim.iter().zip(rim.iter().cycle().skip(1)) {
        let edge = b.xz() - a.xz();
        let d = ray.perp_dot(edge);
        if d.abs() < 1e-9 {
            continue;
        }
        let u = ray.perp_dot(centre - a.xz()) / d;
        if !(0.0..=1.).contains(&u) {
            continue;
        }
        let q = a.lerp(b, u);
        let r = (q.xz() - centre).dot(ray);
        if r <= 0. {
            continue;
        }
        // Keep the top inside the lining and preserve the inside gap.
        // The garment has ease at the rear, so limit growth there using
        // the local height above this vertex rather than the tallest cuff.
        let rise = (q.y - p.y).clamp(0.036, 0.165);
        let limit = (p.xz() - centre).length() + rise * (0.27 + 0.11 * (-ray.y).max(0.));
        let xz = centre + ray * (r - 0.0065).min(limit);
        return Some(Vec3::new(xz.x, q.y + 0.013, xz.y));
    }
    None
}

fn normals(draw: &Draw, first: usize, start: usize) -> Vec<Vec3> {
    let mut normals = vec![Vec3::ZERO; draw.vertices.len() - first];
    for face in draw.indices[start..].chunks_exact(3) {
        let [a, b, c] = [face[0], face[1], face[2]].map(|i| position(&draw.vertices[i as usize]));
        let n = (b - a).cross(c - a).normalize_or_zero();
        for &i in face {
            if i as usize >= first {
                normals[i as usize - first] += n;
            }
        }
    }
    for n in &mut normals {
        *n = n.normalize_or_zero();
    }
    normals
}
