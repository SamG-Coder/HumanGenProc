//! Indexed zero contours for sampled implicit fields. These operate in the
//! recipe's own coordinate system, before any pose or unit conversions.
//!
//! The PSN511 field builders use zero-level marching cubes with descending
//! winding and collapsed edges removed. Preserve their first-encounter
//! order because smoothing and simplification consume that ordering.
//! For general fields, a cube alternating on all six faces uses local
//! contour order. A saddle with exact-zero corners uses the same sign
//! convention on either side of a shared face. Those cases can differ
//! from scikit-image in ordering and in the treatment of saddle ties.

use crate::Surface;

mod saddles;
mod topology;
use topology::{EDGES, Rule};

/// Extract the zero contour of a scalar volume. Samples use C order
/// `(x * ny + y) * nz + z`. The solid has negative values, and triangle
/// normals point toward positive values. Zero samples are classified
/// with the solid. The grid starts at `origin` and the same positive
/// `spacing` applies on each axis.
///
/// The grid must contain at least two finite samples per axis. A field with
/// no sign changes produces an empty surface.
pub fn marching_cubes(
    samples: &[f32],
    shape: [usize; 3],
    origin: [f64; 3],
    spacing: f64,
) -> Surface {
    assert_eq!(
        shape.into_iter().try_fold(1usize, usize::checked_mul),
        Some(samples.len())
    );
    march(shape, origin, spacing, |x, slice| {
        let start = x * slice.len();
        slice.copy_from_slice(&samples[start..start + slice.len()]);
    })
}

/// Streaming variant of [marching_cubes]. Evaluate every lattice point once
/// in x/y/z order. Only two adjacent yz slices are retained.
pub fn marching_cubes_with(
    shape: [usize; 3],
    origin: [f64; 3],
    spacing: f64,
    mut field: impl FnMut([usize; 3]) -> f32,
) -> Surface {
    march(shape, origin, spacing, |x, slice| {
        for (y, row) in slice.chunks_exact_mut(shape[2]).enumerate() {
            for (z, value) in row.iter_mut().enumerate() {
                *value = field([x, y, z]);
            }
        }
    })
}

/// Extract from cells already identified by a field traversal. The caller
/// must include all cells crossing zero, once each, in ascending x/y/z order.
/// Each cell supplies its lower grid corner and eight samples in local C
/// order `4 * dx + 2 * dy + dz`. Shared samples must agree between cells.
pub fn marching_cubes_active(
    shape: [usize; 3],
    origin: [f64; 3],
    spacing: f64,
    cells: impl IntoIterator<Item = ([usize; 3], [f32; 8])>,
) -> Surface {
    let mut extractor = Extractor::new(shape, origin, spacing);
    let mut previous = None;
    for (xyz, samples) in cells {
        assert!(
            previous.is_none_or(|last| last < xyz),
            "cells must be strictly ordered"
        );
        assert!(xyz.into_iter().zip(shape).all(|(i, n)| i < n - 1));
        assert!(samples.iter().all(|v| v.is_finite()));
        previous = Some(xyz);
        let mut mask = 0;
        for (i, value) in samples.into_iter().enumerate() {
            mask |= ((value > 0.) as u8) << i;
        }
        if mask != 0 && mask != 255 {
            extractor.cell(xyz, mask, samples);
        }
    }
    extractor.finish()
}

// Store a crossing on the lower endpoint of its grid edge. Tagging each
// slot with its x coordinate avoids clearing empty rows in sparse fields.
const UNSET: u32 = u32::MAX;
#[derive(Clone, Copy)]
struct Crossings {
    x: usize,
    edges: [u32; 3],
}

struct Extractor {
    nz: usize,
    origin: [f64; 3],
    spacing: f64,
    cache: Vec<[Crossings; 2]>,
    rules: &'static [Rule; 256],
    mesh: Surface,
}

impl Extractor {
    fn new([nx, ny, nz]: [usize; 3], origin: [f64; 3], spacing: f64) -> Self {
        static RULES: std::sync::OnceLock<[Rule; 256]> = std::sync::OnceLock::new();
        assert!(nx >= 2 && ny >= 2 && nz >= 2);
        assert!(spacing.is_finite() && spacing > 0. && origin.iter().all(|x| x.is_finite()));
        let size = ny.checked_mul(nz).expect("grid too large");
        let empty = Crossings {
            x: usize::MAX,
            edges: [UNSET; 3],
        };
        Self {
            nz,
            origin,
            spacing,
            cache: vec![[empty; 2]; size],
            rules: RULES.get_or_init(topology::rules),
            mesh: Surface {
                vertices: Vec::new(),
                triangles: Vec::new(),
            },
        }
    }

    fn cell(&mut self, xyz: [usize; 3], mask: u8, samples: [f32; 8]) {
        let mut cell = Cell {
            xyz,
            nz: self.nz,
            samples,
            cache: &mut self.cache,
            spacing: self.spacing,
            mesh: &mut self.mesh,
        };
        match &self.rules[mask as usize] {
            Rule::Simple(patch) => cell.emit(patch.faces()),
            Rule::Ambiguous(decision) => cell.emit(decision.resolve(samples).faces()),
            Rule::Checkerboard => {
                debug_assert!(matches!(mask, 105 | 150));
                cell.contours();
            }
        }
    }

    fn finish(mut self) -> Surface {
        // An intersection rounded to an endpoint can occur on multiple
        // edges. Weld collapsed triangle edges before translating the mesh.
        weld(&mut self.mesh);
        for point in &mut self.mesh.vertices {
            for (c, offset) in point.iter_mut().zip(self.origin) {
                *c = (f64::from(*c) + offset) as f32;
            }
        }
        self.mesh
    }
}

fn march(
    [nx, ny, nz]: [usize; 3],
    origin: [f64; 3],
    spacing: f64,
    mut fill: impl FnMut(usize, &mut [f32]),
) -> Surface {
    let mut extractor = Extractor::new([nx, ny, nz], origin, spacing);
    let mut low = vec![0.; ny * nz];
    let mut high = vec![0.; ny * nz];
    fill(0, &mut low);
    assert!(low.iter().all(|v| v.is_finite()));
    for x in 0..nx - 1 {
        fill(x + 1, &mut high);
        assert!(high.iter().all(|v| v.is_finite()));
        for y in 0..ny - 1 {
            // Each column supplies the low z corners of the next cell.
            // Corner numbers use xyz as the high, middle and low bits.
            let column = |z: usize| {
                let i = y * nz + z;
                (low[i] > 0.) as u8
                    | (((low[i + nz] > 0.) as u8) << 2)
                    | (((high[i] > 0.) as u8) << 4)
                    | (((high[i + nz] > 0.) as u8) << 6)
            };
            let mut left = column(0);
            for z in 0..nz - 1 {
                let right = column(z + 1);
                let mask = left | (right << 1);
                left = right;
                if mask == 0 || mask == 255 {
                    continue;
                }
                let i = y * nz + z;
                let j = i + nz;
                let samples = [
                    low[i],
                    low[i + 1],
                    low[j],
                    low[j + 1],
                    high[i],
                    high[i + 1],
                    high[j],
                    high[j + 1],
                ];
                extractor.cell([x, y, z], mask, samples);
            }
        }
        std::mem::swap(&mut low, &mut high);
    }
    extractor.finish()
}

struct Cell<'a> {
    xyz: [usize; 3],
    nz: usize,
    samples: [f32; 8],
    cache: &'a mut [[Crossings; 2]],
    spacing: f64,
    mesh: &'a mut Surface,
}

impl Cell<'_> {
    fn index(&self, corner: usize) -> usize {
        let [_, y, z] = self.xyz;
        (y + (corner >> 1 & 1)) * self.nz + z + (corner & 1)
    }

    fn crossing(&mut self, edge: u8) -> u32 {
        let [a, b] = EDGES[edge as usize];
        let axis = 2 - edge as usize / 4;
        let index = self.index(a);
        let x = self.xyz[0] + (a >> 2);
        let slot = &mut self.cache[index][x & 1];
        if slot.x != x {
            slot.x = x;
            slot.edges = [UNSET; 3];
        } else if slot.edges[axis] != UNSET {
            return slot.edges[axis];
        }
        // Inverse absolute field weights give the linear zero crossing.
        // Round grid coordinates first, then apply the physical spacing.
        let da = f64::from(self.samples[a]).abs() + f64::EPSILON;
        let db = f64::from(self.samples[b]).abs() + f64::EPSILON;
        let mut p = std::array::from_fn(|i| (self.xyz[i] + (a >> (2 - i) & 1)) as f32);
        p[axis] = (self.xyz[axis] as f64 + da / (da + db)) as f32;
        let id = self.push(p);
        self.cache[index][x & 1].edges[axis] = id;
        id
    }

    fn push(&mut self, p: [f32; 3]) -> u32 {
        let id = self.mesh.vertices.len();
        assert!(id < UNSET as usize);
        self.mesh
            .vertices
            .push(p.map(|c| (f64::from(c) * self.spacing) as f32));
        id as u32
    }

    // Inverse absolute values keep a central fan close to the zero contour.
    fn centre(&mut self) -> u32 {
        let mut coordinates = [0.; 3];
        let mut total = 0.;
        for (i, value) in self.samples.into_iter().enumerate() {
            let weight = 1. / (f64::EPSILON + f64::from(value).abs());
            total += weight;
            for (j, c) in coordinates.iter_mut().enumerate() {
                if (i >> (2 - j)) & 1 == 1 {
                    *c += weight;
                }
            }
        }
        self.push(std::array::from_fn(|i| {
            (self.xyz[i] as f64 + coordinates[i] / total) as f32
        }))
    }

    fn emit(&mut self, faces: &[[u8; 3]]) {
        let mut centre = None;
        for face in faces {
            // Keep the first encounter order even when reversing winding.
            let [a, b, c] = face.map(|edge| {
                if edge == 12 {
                    *centre.get_or_insert_with(|| self.centre())
                } else {
                    self.crossing(edge)
                }
            });
            self.mesh.triangles.push([c, b, a]);
        }
    }

    fn contours(&mut self) {
        topology::contours(self.samples.map(f64::from), |edges| {
            let mut ids = [0; 12];
            for (&edge, id) in edges.iter().zip(&mut ids) {
                *id = self.crossing(edge);
            }
            let ids = &ids[..edges.len()];
            if ids.len() == 3 {
                self.mesh.triangles.push([ids[0], ids[1], ids[2]]);
                return;
            }
            if ids.len() == 6
                && let Some((pivot, forward)) = topology::hexagon(edges, self.samples[0] > 0.)
            {
                let [a, b, c, d, e, f] = std::array::from_fn(|i| ids[(pivot + i) % 6]);
                let triangles = if forward {
                    [[a, b, c], [a, c, d], [d, e, f], [d, f, a]]
                } else {
                    [[a, b, d], [b, c, d], [d, e, a], [e, f, a]]
                };
                self.mesh.triangles.extend(triangles);
            } else {
                let centre = self.centre();
                for i in 0..ids.len() {
                    self.mesh
                        .triangles
                        .push([centre, ids[i], ids[(i + 1) % ids.len()]]);
                }
            }
        });
    }
}

fn weld(mesh: &mut Surface) {
    let mut parent = Vec::new();
    for &[a, b, c] in &mesh.triangles {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            if mesh.vertices[u as usize] == mesh.vertices[v as usize] {
                if parent.is_empty() {
                    parent = (0..mesh.vertices.len() as u32).collect();
                }
                let root = |mut i: u32| {
                    while parent[i as usize] != i {
                        i = parent[i as usize];
                    }
                    i
                };
                let (r, s) = (root(u), root(v));
                parent[r.max(s) as usize] = r.min(s);
            }
        }
    }
    if parent.is_empty() {
        return;
    }
    // Parents always precede their children. Renumber in encounter order.
    let mut count = 0;
    for i in 0..parent.len() {
        let p = parent[i] as usize;
        if p == i {
            mesh.vertices[count] = mesh.vertices[i];
            parent[i] = count as u32;
            count += 1;
        } else {
            parent[i] = parent[p];
        }
    }
    mesh.vertices.truncate(count);
    mesh.triangles.retain_mut(|face| {
        let [a, b, c] = face.map(|i| parent[i as usize]);
        *face = [a, b, c];
        a != b && b != c && c != a
    });
}

#[cfg(test)]
mod tests;
