//! Cube topology. The corner bits encode x, y, z. Consecutive groups of
//! four edges are parallel to z, y, x. Patches list intersections in
//! encounter order, which affects later floating-point vertex smoothing.

pub(super) const EDGES: [[usize; 2]; 12] = [
    [0, 1],
    [2, 3],
    [4, 5],
    [6, 7],
    [0, 2],
    [1, 3],
    [4, 6],
    [5, 7],
    [0, 4],
    [1, 5],
    [2, 6],
    [3, 7],
];

fn edge(a: usize, b: usize) -> u8 {
    EDGES
        .iter()
        .position(|&e| e == [a.min(b), a.max(b)])
        .unwrap() as u8
}

#[derive(Clone, Copy)]
pub(super) enum Rule {
    Simple(Patch),
    Ambiguous(Decision),
    Checkerboard,
}

#[derive(Clone, Copy)]
pub(super) struct Patch {
    triangles: [[u8; 3]; 9],
    count: u8,
}

#[derive(Clone, Copy)]
pub(super) struct Decision {
    pattern: u8,
    frame: Frame,
    inverted: bool,
}

impl Decision {
    pub(super) fn resolve(&self, samples: [f32; 8]) -> Patch {
        let local = self.frame.vertices.map(|i| f64::from(samples[i as usize]));
        let o = self.frame.vertices[0];
        let mut patch = super::saddles::triangulate(
            self.pattern,
            local,
            o,
            self.inverted,
            (self.frame.vertices[4] ^ o) == X as u8,
        );
        for t in &mut patch.triangles[..patch.count as usize] {
            *t = t.map(|e| self.frame.edges[e as usize]);
            if self.frame.reflected ^ self.inverted {
                t.swap(0, 2);
            }
        }
        patch
    }
}

impl Patch {
    pub(super) fn faces(&self) -> &[[u8; 3]] {
        &self.triangles[..self.count as usize]
    }

    pub(super) fn new(faces: &[[u8; 3]]) -> Self {
        let mut triangles = [[0; 3]; 9];
        triangles[..faces.len()].copy_from_slice(faces);
        Self {
            triangles,
            count: faces.len() as u8,
        }
    }

    // Fan from the trilinear cell's centre (edge code 12). Reversing
    // the ring reverses both its orientation and first-encounter order.
    pub(super) fn ring(edges: &[u8], reverse: bool) -> Self {
        let mut patch = Self::new(&[]);
        patch.count = edges.len() as u8;
        for (i, &a) in edges.iter().enumerate() {
            let b = edges[(i + 1) % edges.len()];
            patch.triangles[i] = if reverse { [b, a, 12] } else { [12, a, b] };
        }
        patch
    }
}

// Asymptotic decider for a bilinear face. Break ties toward connecting
// positive corners, independently of the direction of traversal.
pub(super) fn dominates(a: f64, b: f64, c: f64, d: f64) -> bool {
    let determinant = a * c - b * d;
    if determinant.abs() <= f64::EPSILON {
        a > 0.
    } else {
        determinant > 0.
    }
}

const X: usize = 4;
const Y: usize = 2;
const Z: usize = 1;

// A corner and the image of the local x direction specify a proper cube
// rotation. The parity of the corner fixes the other two directions.
#[derive(Clone, Copy)]
struct Frame {
    vertices: [u8; 8],
    edges: [u8; 13],
    reflected: bool,
}

impl Frame {
    fn new(origin: usize, x: usize, reflected: bool) -> Self {
        let (mut y, mut z) = match x {
            X => (Y, Z),
            Y => (Z, X),
            Z => (X, Y),
            _ => unreachable!(),
        };
        if (origin.count_ones() & 1 != 0) ^ reflected {
            std::mem::swap(&mut y, &mut z);
        }
        let vertices = [0, z, y, y | z, x, x | z, x | y, 7].map(|v| v ^ origin);
        let mut edges = [12; 13];
        for (i, [a, b]) in EDGES.into_iter().enumerate() {
            edges[i] = edge(vertices[a], vertices[b]);
        }
        Self {
            vertices: vertices.map(|i| i as u8),
            edges,
            reflected,
        }
    }

    fn mask(&self, pattern: u8) -> usize {
        let mut mask = 0;
        for (i, v) in self.vertices.into_iter().enumerate() {
            mask |= (((pattern >> i) & 1) as usize) << v;
        }
        mask
    }

    fn patch(&self, faces: &[[u8; 3]], invert: bool) -> Patch {
        let mut patch = Patch::new(faces);
        for tri in &mut patch.triangles[..faces.len()] {
            *tri = tri.map(|e| self.edges[e as usize]);
            if invert {
                tri.swap(1, 2);
            }
        }
        patch
    }
}

/// Generate the regular configurations from one patch per symmetry class.
/// A rotationally symmetric sign pattern can still have several choices of
/// diagonal and first edge. Specify just the tie-breaking frames to retain
/// the original modelling scripts' ordering on these cells.
pub(super) fn rules() -> [Rule; 256] {
    // Two fully alternating masks (105 and 150) remain after installing
    // all other nonempty symmetry classes.
    let mut rules = [Rule::Checkerboard; 256];
    let mut install = |pattern, frames: &[(usize, usize)], faces: &[[u8; 3]]| {
        for &(origin, axis) in frames {
            let r = Frame::new(origin, axis, false);
            let mask = r.mask(pattern);
            rules[mask] = Rule::Simple(r.patch(faces, false));
            rules[mask ^ 255] = Rule::Simple(r.patch(faces, true));
        }
    };

    // One corner, two neighbours, and three corners of one square.
    install(
        1,
        &[
            (0, X),
            (1, Y),
            (2, X),
            (3, Z),
            (4, Y),
            (5, Y),
            (6, Z),
            (7, Z),
        ],
        &[[0, 8, 4]],
    );
    install(
        3,
        &[
            (0, X),
            (2, X),
            (3, Z),
            (3, X),
            (0, Y),
            (5, Y),
            (4, Y),
            (2, Z),
            (4, X),
            (7, Z),
            (5, Z),
            (7, Y),
        ],
        &[[5, 8, 4], [9, 8, 5]],
    );
    for p in 0..8 {
        install(
            7,
            &[(p, X), (p, Y), (p, Z)],
            &[[5, 10, 1], [5, 9, 10], [9, 8, 10]],
        );
    }

    // An entire square, three neighbours of a corner, and the two
    // chiral four-corner paths.
    install(15, &[(0, X), (5, Y), (3, Z)], &[[9, 8, 11], [11, 8, 10]]);
    install(
        23,
        &[(0, X), (1, Y), (3, Z), (5, Y)],
        &[[2, 6, 10], [9, 2, 10], [9, 10, 1], [9, 1, 5]],
    );
    install(
        27,
        &[(0, X), (3, Z), (0, Y), (3, X), (5, Y), (5, Z)],
        &[[1, 11, 9], [1, 9, 6], [1, 6, 4], [6, 9, 2]],
    );
    install(
        29,
        &[(0, X), (6, X), (3, Z), (5, Y), (6, Z), (6, Y)],
        &[[5, 10, 11], [5, 2, 10], [5, 0, 2], [6, 10, 2]],
    );

    let mut decide = |pattern, frame: Frame| {
        let mask = frame.mask(pattern);
        for (m, inverted) in [(mask, false), (mask ^ 255, true)] {
            rules[m] = Rule::Ambiguous(Decision {
                pattern,
                frame,
                inverted,
            });
        }
    };

    // A single alternating square, with two opposite corners occupied.
    for (o, axis) in [
        (0, X),
        (2, X),
        (5, Y),
        (6, Z),
        (4, Y),
        (7, Z),
        (4, Z),
        (2, Y),
        (7, X),
        (3, Z),
        (6, Y),
        (6, X),
    ] {
        decide(6, Frame::new(o, axis, false));
    }

    // Three occupied neighbours, a body diagonal, or an isolated
    // corner opposite a pair. Reflections preserve diagonal choices.
    for o in 0usize..8 {
        let odd = o.count_ones() % 2 != 0;
        let frame = Frame::new(o, X, o >= 4);
        decide(22, frame);
        if o < 4 {
            decide(24, frame);
        }
        for (axis, reflected) in [(X, o >= 4), (Y, !odd), (Z, odd)] {
            decide(25, Frame::new(o, axis, reflected));
        }
    }

    // Two adjacent alternating faces.
    for (o, axis) in [
        (0, X),
        (5, X),
        (6, X),
        (7, X),
        (1, Y),
        (2, Y),
        (4, Y),
        (7, Y),
        (1, Z),
        (2, Z),
        (5, Z),
        (6, Z),
    ] {
        let reflect = !matches!((o, axis), (0, X) | (1, Z) | (2, Z));
        decide(30, Frame::new(o, axis, reflect));
    }

    // Opposite alternating faces. Keep the same distinguished diagonal
    // under sign changes, so all six frames use their own interior test.
    for (o, axis, reflected) in [
        (0, X, false),
        (2, X, true),
        (2, Z, true),
        (7, Z, false),
        (6, Z, true),
        (3, Z, false),
    ] {
        let frame = Frame::new(o, axis, reflected);
        rules[frame.mask(60)] = Rule::Ambiguous(Decision {
            pattern: 60,
            frame,
            inverted: false,
        });
    }
    rules
}

// In a checkerboard every edge crosses zero. Resolve all six square
// faces independently and follow the resulting oriented boundary cycles.
pub(super) fn contours(values: [f64; 8], mut emit: impl FnMut(&[u8])) {
    const FACES: [[usize; 4]; 6] = [
        [0, 1, 3, 2],
        [4, 6, 7, 5],
        [0, 4, 5, 1],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 5, 7, 3],
    ];
    let mut next = [u8::MAX; 12];
    for corners in FACES {
        let v = corners.map(|c| values[c]);
        let mut connect = |i, j| {
            let index = |i: usize| edge(corners[i], corners[(i + 1) % 4]);
            let (start, end) = if v[i] > 0. { (i, j) } else { (j, i) };
            next[index(start) as usize] = index(end);
        };
        if dominates(v[0], v[1], v[2], v[3]) {
            connect(0, 1);
            connect(2, 3);
        } else {
            connect(0, 3);
            connect(1, 2);
        }
    }
    let mut ring = [0; 12];
    for start in 0..12 {
        let mut i = start;
        let mut n = 0;
        while next[i] != u8::MAX {
            ring[n] = i as u8;
            n += 1;
            i = std::mem::replace(&mut next[i], u8::MAX) as usize;
        }
        if n != 0 {
            debug_assert!(n >= 3 && i == start);
            emit(&ring[..n]);
        }
    }
}

// A six-edge contour has a central diagonal joining opposite parallel
// cube edges. When all three axes permit such a split, use the orientation
// of the x crossings to choose between the y and z diagonals.
pub(super) fn hexagon(edges: &[u8], positive: bool) -> Option<(usize, bool)> {
    let opposite = |i: usize| edges[i] ^ edges[i + 3] == 3;
    let symmetric = (0..3).all(opposite);
    let pivot = if symmetric {
        let group = if edges.contains(&8) { 1 } else { 0 };
        edges.iter().position(|e| e / 4 == group)?
    } else {
        (0..3).find(|&i| opposite(i))?
    };
    let forward = match edges[pivot] / 4 {
        0 => symmetric,
        1 => !symmetric,
        _ => edges.contains(&9),
    };
    Some((pivot, forward == positive))
}
