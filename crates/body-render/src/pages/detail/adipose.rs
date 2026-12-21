//! Register both T02 surfaces to a refined T09 patch. The original recorded
//! bindings remain in source order. Lip openings get two independent rims,
//! with no subcutaneous mesh extending across the oral cavity.

mod rim;

use super::{BASE, Batch, FACES, MASK, SkinDetail, Vec3, WEIGHT, pack_component, position};
use human_assembly::{Assembly, Mesh};

const SHELL_FACES: usize = 265_461;
const MISSING: u32 = u32::MAX;
type Pair = [u32; 2];

fn sorted(mut v: [u32; 3]) -> [u32; 3] {
    v.sort_unstable();
    v
}

fn skin_id(vertex: &[u32; 6]) -> u32 {
    let [_, _, a, b] = vertex[5].to_ne_bytes();
    u32::from_le_bytes([a, b, vertex[3].to_ne_bytes()[3] & 3, 0])
}

// stamp_skin_ids has already established the ordered correspondence. Match
// using all three source IDs. The loop order and triangulation differ between
// shells, and T09 has extra points around the eyelids.
fn cut(detail: &SkinDetail, skin: &Mesh, batch: &mut Batch) -> Result<Vec<Pair>, String> {
    if skin.vertices.len() != BASE as usize
        || skin.triangles.len() != FACES as usize
        || batch.indices.len() != 532_372 * 3
    {
        return Err("Unexpected T02 attachment inventory".into());
    }
    let mut touched = vec![false; BASE as usize];
    let mut faces = Vec::with_capacity(detail.removed.len());
    for &id in &detail.removed {
        let face = skin.triangles[id as usize];
        for v in face {
            touched[v as usize] = true;
        }
        faces.push(sorted(face));
    }
    faces.sort_unstable();
    let mut source = vec![[MISSING; 2]; BASE as usize];
    let mut removed = [0; 2];
    let mut dst = 0;
    for face in 0..2 * SHELL_FACES {
        let side = face / SHELL_FACES;
        let start = 3 * face;
        if face % SHELL_FACES >= 12 {
            let draw: [u32; 3] = std::array::from_fn(|k| batch.indices[start + k]);
            let ids = draw.map(|v| skin_id(&batch.vertices[v as usize]));
            for (id, v) in ids.into_iter().zip(draw) {
                if !(8..BASE).contains(&id) {
                    return Err("Missing T02 skin binding".into());
                }
                source[id as usize][side] = v;
            }
            if ids.into_iter().all(|id| touched[id as usize])
                && faces.binary_search(&sorted(ids)).is_ok()
            {
                removed[side] += 1;
                continue;
            }
        }
        if dst != start {
            batch.indices.copy_within(start..start + 3, dst);
        }
        dst += 3;
    }
    if removed != [faces.len(); 2] {
        return Err("Skin cuts do not match both T02 shells".into());
    }
    // Retain the existing side walls, which follow both full shell draws.
    let walls = 6 * SHELL_FACES;
    batch.indices.copy_within(walls.., dst);
    batch.indices.truncate(dst + batch.indices.len() - walls);
    Ok(source)
}

#[derive(Default)]
struct Site {
    skin: Vec3,
    normal: Vec3,
    offset: [Vec3; 2],
    depth: [f32; 2],
    draw: Pair,
    changed: usize,
}

impl Site {
    fn fixed(skin: &Mesh, batch: &Batch, id: u32, draw: Pair) -> Result<Self, String> {
        if draw.contains(&MISSING) {
            return Err("Detail point has no matching T02 pair".into());
        }
        let skin = Vec3::from(skin.vertices[id as usize]);
        Ok(Self {
            skin,
            offset: draw.map(|d| position(&batch.vertices[d as usize]) - skin),
            draw,
            ..Self::default()
        })
    }

    fn set_limit(&mut self, limit: f32) {
        self.depth[1] = self.depth[1].min(limit);
        self.depth[0] = self.depth[0].min(0.95 * self.depth[1]);
    }

    fn point(&self, side: usize) -> Vec3 {
        self.skin + self.offset[side]
    }

    // At a fixed seam the face area gradient can have a tangent component.
    // Keep this step inside the measured clearance ball and leave a strictly
    // positive gap between the skin and each successive surface.
    fn shift(&mut self, side: usize, step: Vec3) {
        let offset = self.offset[side] + step;
        let depth = self.depth[side];
        let min = if side == 0 {
            0.01 * depth
        } else {
            -self.offset[0].dot(self.normal) + 0.001 * depth
        };
        let tangent = (offset - self.normal * offset.dot(self.normal))
            .clamp_length_max((depth * depth - min * min).max(0.).sqrt());
        let max = (depth * depth - tangent.length_squared()).max(0.).sqrt();
        let inset = (-offset.dot(self.normal)).min(max).max(min);
        self.offset[side] = tangent - self.normal * inset;
    }
}

struct Face {
    ids: [usize; 3],
    area: Vec3,
}

fn area([a, b, c]: [Vec3; 3]) -> Vec3 {
    (b - a).cross(c - a)
}

fn fit(sites: &mut [Site], faces: &[Face], editable: usize) {
    for item in &mut sites[..editable] {
        item.normal = item.normal.normalize_or_zero();
    }
    // At a strongly skewed crease the area-weighted vertex direction can
    // graze or even leave the skin on a small incident face. Project the
    // direction into that face's inward half-space before limiting depth.
    for face in faces {
        let n = face.area;
        let threshold = 0.05 * n.length();
        for i in face.ids {
            if i < editable && n.dot(sites[i].normal) < threshold {
                let direction = &mut sites[i].normal;
                let adjustment = (threshold - n.dot(*direction)) / n.length_squared();
                *direction = (*direction + n * adjustment).normalize_or_zero();
            }
        }
    }
    // Wherever adjacent inward normals converge, leave a margin before
    // their common focal distance. Concave edges impose no thickness limit.
    for face in faces {
        let [a, b, c] = face.ids;
        for (i, j) in [(a, b), (b, c), (c, a)] {
            if i >= editable || j >= editable {
                continue;
            }
            let d = sites[i].skin - sites[j].skin;
            let k = d.dot(sites[i].normal - sites[j].normal);
            if k > 0. {
                let limit = 0.9 * d.length_squared() / k;
                sites[i].set_limit(limit);
                sites[j].set_limit(limit);
            }
        }
    }
    for item in &mut sites[..editable] {
        if item.skin.y < 1.46 && item.normal != Vec3::ZERO {
            item.offset = item.depth.map(|d| -d * item.normal);
        }
    }
    prevent_folds(sites, faces, editable);
}

// Acute creases can still fold after interpolation. Backtrack only
// inverted or near-singular faces and revisit their immediate neighbours.
fn prevent_folds(sites: &mut [Site], faces: &[Face], editable: usize) {
    for pass in 1..=32 {
        let mut moved = false;
        for face in faces {
            let ids = face.ids;
            if ids.iter().all(|&i| sites[i].changed + 1 < pass) {
                continue;
            }
            let n = face.area;
            let reference = n.length_squared();
            let interior = ids.iter().all(|&i| i < editable);
            for side in 0..2 {
                let points = ids.map(|i| sites[i].point(side));
                let face_normal = area(points);
                let signed = face_normal.dot(n);
                // A triangle may keep its original winding yet cut through
                // the other shell. Check the inward loft at each corner.
                let crossed = interior
                    && ids.iter().any(|&i| {
                        let normal = sites[i].normal;
                        face_normal.dot(normal) < 0.01 * n.dot(normal)
                    });
                if signed >= 0.01 * reference && !crossed {
                    continue;
                }
                if interior {
                    for i in ids {
                        let site = &mut sites[i];
                        if site.changed != pass {
                            site.offset = site.offset.map(|v| v * 0.75);
                            site.changed = pass;
                            moved = true;
                        }
                    }
                } else {
                    // Fixed boundary positions can make a radial retreat
                    // impossible. Use the area gradient on movable corners.
                    let grad: [Vec3; 3] = std::array::from_fn(|k| {
                        if ids[k] < editable {
                            (points[(k + 1) % 3] - points[(k + 2) % 3]).cross(n)
                        } else {
                            Vec3::ZERO
                        }
                    });
                    let norm = grad.iter().map(|v| v.length_squared()).sum::<f32>();
                    if norm <= 0. {
                        continue;
                    }
                    for (i, g) in ids.into_iter().zip(grad) {
                        if i < editable {
                            let site = &mut sites[i];
                            let step = g * ((0.10 * reference - signed) / norm);
                            site.shift(side, step);
                            site.changed = pass;
                            moved = true;
                        }
                    }
                }
            }
        }
        if !moved {
            break;
        }
    }
}

impl SkinDetail {
    fn sites(&self, skin: &Mesh, batch: &Batch, source: &[Pair]) -> Result<Vec<Site>, String> {
        // The new points are followed by fixed boundary sites. Counting
        // their references avoids doubling the vector on the first push.
        let boundary = self.triangles.iter().filter(|&&id| id < BASE).count();
        let mut sites = Vec::with_capacity(self.points.len() + boundary.min(BASE as usize));
        for (point, binding) in self.points.iter().zip(self.anchors.chunks_exact(3)) {
            let mut item = Site::default();
            let mut best = 0;
            for &word in binding {
                let id = word & MASK;
                let weight = word >> 18;
                if weight == 0 {
                    continue;
                }
                let origin = Site::fixed(skin, batch, id, source[id as usize])?;
                let fraction = weight as f32 / WEIGHT as f32;
                item.skin += origin.skin * fraction;
                for side in 0..2 {
                    item.offset[side] += origin.offset[side] * fraction;
                    item.depth[side] += origin.offset[side].length() * fraction;
                }
                if weight > best {
                    item.draw = origin.draw;
                    best = weight;
                }
            }
            item.skin += point.offset;
            if point.clearance > 0. {
                item.set_limit(point.clearance);
            }
            sites.push(item);
        }
        Ok(sites)
    }

    pub(in crate::pages) fn apply_adipose(
        &self,
        body: &Assembly,
        batch: &mut Batch,
    ) -> Result<(), String> {
        let skin = body.meshes.get(1652).ok_or("Missing T09 reference")?;
        let source = cut(self, skin, batch)?;
        let mut sites = self.sites(skin, batch, &source)?;
        let editable = sites.len();
        let mut border = vec![usize::MAX; BASE as usize];
        let mut surface = Vec::with_capacity(self.triangles.len() / 3);
        let mut lips = Vec::new();
        let mut rims = Vec::new();
        for tri in self.triangles.chunks_exact(3) {
            let mut ids = [0; 3];
            let mut lining = [false; 3];
            for (k, &id) in tri.iter().enumerate() {
                ids[k] = if id < BASE {
                    let slot = &mut border[id as usize];
                    if *slot == usize::MAX {
                        *slot = sites.len();
                        sites.push(Site::fixed(skin, batch, id, source[id as usize])?);
                    }
                    *slot
                } else {
                    let i = (id - BASE) as usize;
                    lining[k] = matches!(self.points[i].class, 3 | 4);
                    i
                };
            }
            if lining.contains(&true) {
                // Only the edge joining two lip points belongs to the cut.
                // Its direction is already opposite the outer skin face.
                if lining.iter().filter(|&&v| v).count() == 1 {
                    let k = lining.iter().position(|&v| v).unwrap();
                    rims.push([ids[(k + 1) % 3], ids[(k + 2) % 3]]);
                }
            } else if sites[ids[0]].skin.y >= 1.46 {
                // A split lip edge interpolates its original T02 hosts
                // directly. It does not need a new inward extrusion.
                lips.push(ids);
            } else {
                let area = area(ids.map(|i| sites[i].skin));
                for i in ids {
                    sites[i].normal += area;
                }
                surface.push(Face { ids, area });
            }
        }
        drop(border);
        drop(source);
        fit(&mut sites, &surface, editable);
        // Each input face yields at most two output faces, including the
        // lip rims. Grow once instead of doubling both full T02 streams.
        batch.vertices.reserve_exact(2 * editable);
        batch.indices.reserve_exact(2 * self.triangles.len());
        let start = batch.vertices.len();
        for (i, point) in self.points.iter().enumerate() {
            if matches!(point.class, 3 | 4) {
                continue;
            }
            let site = &mut sites[i];
            for side in 0..2 {
                let mut vertex = batch.vertices[site.draw[side] as usize];
                vertex[..3].copy_from_slice(&site.point(side).to_array().map(f32::to_bits));
                // The same T09 attachment index moves both shell points.
                let mut normal = vertex[3].to_ne_bytes();
                normal[3] = 0u8.wrapping_sub(1 + 4 * point.class + (i >> 16) as u8);
                vertex[3] = u32::from_ne_bytes(normal);
                let mut params = vertex[5].to_ne_bytes();
                params[2..].copy_from_slice(&(i as u16).to_le_bytes());
                vertex[5] = u32::from_ne_bytes(params);
                site.draw[side] = batch.vertices.len() as u32;
                batch.vertices.push(vertex);
            }
        }
        let first = batch.indices.len();
        for ids in surface.into_iter().map(|f| f.ids).chain(lips) {
            let [[a, x], [b, y], [c, z]] = ids.map(|i| sites[i].draw);
            batch.indices.extend([a, b, c, x, z, y]);
        }
        for ids in rims {
            let [[a, x], [b, y]] = ids.map(|i| sites[i].draw);
            batch.indices.extend([a, b, y, a, y, x]);
        }
        if self.has_mouth() {
            rim::fit(self, skin, batch)?;
        }
        smooth_added_normals(batch, start, first);
        Ok(())
    }
}

fn smooth_added_normals(batch: &mut Batch, start: usize, first: usize) {
    let mut normals = vec![Vec3::ZERO; batch.vertices.len() - start];
    for tri in batch.indices[first..].chunks_exact(3) {
        let ids: [usize; 3] = std::array::from_fn(|k| tri[k] as usize);
        let n = area(ids.map(|i| position(&batch.vertices[i])));
        for i in ids {
            if i >= start {
                normals[i - start] += n;
            }
        }
    }
    for (vertex, n) in batch.vertices[start..].iter_mut().zip(normals) {
        if let Some(n) = n.try_normalize() {
            let mut word = vertex[3].to_ne_bytes();
            word[..3].copy_from_slice(&n.to_array().map(pack_component));
            vertex[3] = u32::from_ne_bytes(word);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    fn assert_closed(indices: &[u32]) {
        // The original T02 is watertight. Every new edge (including the
        // severed upper and lower lip rims) must still have one opposite.
        let mut edges = Vec::with_capacity(indices.len());
        for triangle in indices.chunks_exact(3) {
            for k in 0..3 {
                let a = u64::from(triangle[k]);
                let b = u64::from(triangle[(k + 1) % 3]);
                assert_ne!(a, b);
                edges.push((a.min(b) << 33) | (a.max(b) << 1) | u64::from(a > b));
            }
        }
        edges.sort_unstable();
        assert_eq!(edges.len() % 2, 0);
        for pair in edges.chunks_exact(2) {
            assert_eq!(pair[0] ^ 1, pair[1]);
        }
        assert!(edges.windows(2).all(|p| p[0] != p[1]));
    }

    #[test]
    fn convergent_normals_keep_both_layers_ordered() {
        let points = [Vec3::ZERO, Vec3::X * 0.002, Vec3::Y * 0.002];
        let mut sites = points.map(|skin| Site {
            skin,
            normal: Vec3::new(skin.x * 1000. - 1., 0., 1.),
            depth: [0.0014, 0.0044],
            ..Site::default()
        });
        sites[2].set_limit(0.0009);
        let face = Face {
            ids: [0, 1, 2],
            area: area(points),
        };
        fit(&mut sites, std::slice::from_ref(&face), 3);
        for side in 0..2 {
            assert!(area(face.ids.map(|i| sites[i].point(side))).dot(face.area) > 0.);
        }
        for site in &sites {
            assert!(site.point(0).z < 0.);
            assert!(site.point(1).z < site.point(0).z);
        }
        assert!(sites[2].offset[1].length() <= 0.000_901);
    }

    #[test]
    fn skewed_crease_keeps_both_shells_inside_the_skin() {
        let points = [Vec3::ZERO, Vec3::X * 0.005, Vec3::Y * 0.005];
        let mut sites = points.map(|skin| Site {
            skin,
            normal: Vec3::Z,
            depth: [0.0014, 0.0044],
            ..Site::default()
        });
        // The neighbouring faces dominate the small incident face here.
        sites[0].normal = Vec3::new(1., 0., -0.01);
        let face = Face {
            ids: [0, 1, 2],
            area: area(points),
        };
        fit(&mut sites, std::slice::from_ref(&face), 3);
        for site in sites {
            assert!(site.point(0).z < 0.);
            assert!(site.point(1).z < site.point(0).z);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires the private assembly, fat captures and HGP_DETAIL_TEST raw HGD1"]
    fn original_skin_and_shell_attachments() {
        use crate::pages::{contact, prepare};
        use human_assembly::states::Presets;
        use std::{fs, path::Path};
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        let raw = fs::read(std::env::var("HGP_DETAIL_TEST").unwrap()).unwrap();
        let detail = SkinDetail::parse(&raw, &vec![0; BASE as usize]).unwrap();
        let base = human_assembly::load_reader(
            &fs::read_to_string(root.join("assembly/manifest.json")).unwrap(),
            fs::File::open(root.join("assembly/data.bin")).unwrap(),
        )
        .unwrap();
        let mut presets = Presets::capture(&base).unwrap();
        drop(base);
        let mut total = 0;
        for percent in 12..=32 {
            let (key, bytes) = if percent == 12 {
                (String::new(), Vec::new())
            } else {
                let key = format!("fat/{percent}");
                let bytes = fs::read(root.join(format!("{key}.bin"))).unwrap();
                (key, bytes)
            };
            let (body, _) = presets.stage(&key, &bytes, &[]).unwrap();
            let mut batch = prepare(&body.meshes[57], None, None, 0, Default::default()).unwrap();
            contact::stamp_skin_ids(body, &mut batch).unwrap();
            let start = batch.vertices.len();
            let first = batch.indices.len() - 6 * detail.removed.len();
            let before = std::time::Instant::now();
            detail.apply_adipose(body, &mut batch).unwrap();
            let elapsed = before.elapsed();
            if detail.has_mouth() {
                rim::check_shells(&detail, &body.meshes[1652], &batch);
            }
            if percent == 12 {
                assert_closed(&batch.indices);
            }
            let mut rest = body.meshes[1652]
                .vertices
                .iter()
                .copied()
                .map(Vec3::from)
                .collect::<Vec<_>>();
            for (point, words) in detail.points.iter().zip(detail.anchors.chunks_exact(3)) {
                let mut pos = Vec3::ZERO;
                for &word in words {
                    pos += rest[(word & MASK) as usize] * ((word >> 18) as f32 / WEIGHT as f32);
                }
                rest.push(pos + point.offset);
            }
            let mut inversions = [0; 2];
            let mut rms = 0.;
            let mut normals = vec![Vec3::ZERO; rest.len()];
            for (id, vertex) in batch.vertices[start..].iter().enumerate() {
                let tag = 0u8.wrapping_sub(vertex[3].to_ne_bytes()[3]) - 1;
                let source = ((skin_id(vertex) & 0xffff) | (u32::from(tag & 3) << 16)) as usize;
                let point = &detail.points[source];
                assert_eq!(point.class, tag >> 2);
                let distance = rest[BASE as usize + source].distance(position(vertex));
                if point.clearance > 0. {
                    assert!(
                        distance <= point.clearance + 0.000_000_5,
                        "exceeded bone bound at {id}"
                    );
                }
                rms += distance * distance;
            }
            let mut pair = batch.indices[first..].chunks_exact(6);
            for tri in detail.triangles.chunks_exact(3) {
                let [a, b, c] = std::array::from_fn(|k| rest[tri[k] as usize]);
                if a.y >= 1.46 {
                    continue;
                }
                let original = area([a, b, c]);
                for &id in tri {
                    normals[id as usize] += original;
                }
                let draw = pair.next().unwrap();
                for side in 0..2 {
                    let n = area(std::array::from_fn(|k| {
                        position(&batch.vertices[draw[3 * side + k] as usize])
                    }));
                    if (if side == 0 { n } else { -n }).dot(original) <= 0. {
                        inversions[side] += 1;
                    }
                }
            }
            for pair in batch.vertices[start..].chunks_exact(2) {
                let tag = 0u8.wrapping_sub(pair[0][3].to_ne_bytes()[3]) - 1;
                let index = (skin_id(&pair[0]) & 0xffff) | (u32::from(tag & 3) << 16);
                let id = (BASE + index) as usize;
                if rest[id].y < 1.46 {
                    let outer = position(&pair[0]);
                    let inner = position(&pair[1]);
                    assert!(
                        (rest[id] - outer).dot(normals[id]) > 0.,
                        "outside skin at {id}"
                    );
                    assert!(
                        (outer - inner).dot(normals[id]) > 0.,
                        "crossed shells at {id}"
                    );
                }
            }
            println!(
                "{percent}% {elapsed:?} flipped {inversions:?}, rms {} mm",
                1000. * (rms / (batch.vertices.len() - start) as f32).sqrt()
            );
            total += inversions.iter().sum::<usize>();
        }
        assert_eq!(total, 0);
    }
}
