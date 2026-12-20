//! Rigid dual quaternion armature replay, evaluated world millimetres.
use std::{env, fs, path::Path};

type Quat = [f64; 4];
type Point = [f64; 3];

fn dot(a: Quat, b: Quat) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn mul([w, x, y, z]: Quat, [r, a, b, c]: Quat) -> Quat {
    [
        w * r - x * a - y * b - z * c,
        w * a + x * r + y * c - z * b,
        w * b - x * c + y * r + z * a,
        w * c + x * b - y * a + z * r,
    ]
}

#[derive(Clone, Copy, Default)]
struct Transform {
    real: Quat,
    dual: Quat,
}
impl Transform {
    fn new(real: Quat, [x, y, z]: Point) -> Self {
        Self {
            real,
            dual: mul([0., x, y, z], real).map(|v| v * 0.5),
        }
    }

    fn add(&mut self, other: Self, weight: f64) {
        let w = if dot(self.real, other.real) < 0. {
            -weight
        } else {
            weight
        };
        for k in 0..4 {
            self.real[k] += other.real[k] * w;
            self.dual[k] += other.dual[k] * w;
        }
    }

    fn apply(self, [x, y, z]: Point) -> Point {
        let [w, i, j, k] = self.real;
        let norm = dot(self.real, self.real);
        assert!(norm > 1e-10 && norm.is_finite());
        let p = mul(self.real, [0., x, y, z]);
        let result = mul(
            std::array::from_fn(|n| p[n] + 2. * self.dual[n]),
            [w, -i, -j, -k],
        );
        std::array::from_fn(|n| result[n + 1] / norm)
    }
}

fn number(b: &mut &[u8]) -> u32 {
    let (x, rest) = b.split_at(4);
    *b = rest;
    u32::from_le_bytes(x.try_into().unwrap())
}
fn floats<const N: usize>(b: &mut &[u8]) -> [f64; N] {
    std::array::from_fn(|_| f32::from_bits(number(b)) as f64)
}
fn distance(a: Point, b: Point) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f64>()
        .sqrt()
}

fn main() {
    let dir = env::args().nth(1).unwrap();
    let base = Path::new(&dir);
    let layout = fs::read_to_string(base.join("layout.txt")).unwrap();
    let mut fields = layout
        .split_whitespace()
        .map(|v| v.parse::<usize>().unwrap());
    let bones = fields.next().unwrap();
    let meshes = fields.next().unwrap();
    let source = fs::read(base.join("bind.bin")).unwrap();
    let shapes: Vec<_> = (0..meshes)
        .map(|_| (fields.next().unwrap(), fields.next().unwrap()))
        .collect();
    for frame in fields {
        let reference = fs::read(base.join(format!("{frame}.bin"))).unwrap();
        let mut pose = reference.as_slice();
        let mut bind = source.as_slice();
        let palette: Vec<_> = (0..bones)
            .map(|_| Transform::new(floats(&mut pose), floats(&mut pose)))
            .collect();
        for (id, &(n, m)) in shapes.iter().enumerate() {
            let rest: Vec<Point> = (0..n).map(|_| floats(&mut bind)).collect();
            let mut transforms = vec![Transform::default(); n];
            for _ in 0..m {
                let v = number(&mut bind) as usize;
                let b = number(&mut bind) as usize;
                let [weight] = floats(&mut bind);
                transforms[v].add(palette[b], weight);
            }
            let (mut max_err, mut squared, mut motion) = (0_f64, 0_f64, 0_f64);
            for (p, t) in rest.into_iter().zip(transforms) {
                let expected = floats(&mut pose);
                let err = distance(t.apply(p), expected);
                assert!(err.is_finite());
                max_err = max_err.max(err);
                squared += err * err;
                motion = motion.max(distance(p, expected));
            }
            println!("{frame},{id},{max_err},{squared},{motion}");
        }
        assert!(pose.is_empty() && bind.is_empty());
    }
}

#[test]
fn antipodal_and_blended_translation() {
    let mut t = Transform::default();
    t.add(Transform::new([1., 0., 0., 0.], [1., 0., 0.]), 0.25);
    t.add(Transform::new([-1., 0., 0., 0.], [0., 4., 0.]), 0.75);
    assert_eq!(t.apply([1., 2., 0.]), [1.25, 5., 0.]);
}

#[test]
fn rotate_then_translate() {
    let t = Transform::new([0., 0., 1., 0.], [1., 2., 3.]);
    assert_eq!(t.apply([2., 3., 4.]), [-1., 5., -1.]);
}
