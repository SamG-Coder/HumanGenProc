//! Project the BlenderCLI leg measurements to four co-registered views.
//! Run only on the private intermediate streams, never on user uploads.
use human_body_render::leg_depth::{self as grid, HEIGHT, MISSING, PIXELS, SCALE, TOP, WIDTH};
use human_capture_codec::{decode, encode};
use sha2::{Digest, Sha256};
use std::{env, fs, path::Path};

type Point = [f32; 5];

struct Mesh {
    points: Vec<Point>,
    faces: Vec<[usize; 3]>,
}

impl Mesh {
    fn read(path: &Path) -> Self {
        let bytes = fs::read(path).expect("Read the private leg measurement");
        let mut words = bytes
            .chunks_exact(4)
            .map(|x| u32::from_le_bytes(x.try_into().unwrap()));
        let n = words.next().unwrap() as usize;
        let m = words.next().unwrap() as usize;
        assert!(n > 0 && m > 0 && n < 4_000_000 && m < 6_000_000);
        assert_eq!(bytes.len(), 8 + n * 20 + m * 12);
        let points = (0..n)
            .map(|_| {
                std::array::from_fn(|_| {
                    let v = f32::from_bits(words.next().unwrap());
                    assert!(v.is_finite());
                    v
                })
            })
            .collect();
        let faces = (0..m)
            .map(|_| {
                std::array::from_fn(|_| {
                    let id = words.next().unwrap() as usize;
                    assert!(id < n);
                    id
                })
            })
            .collect();
        Self { points, faces }
    }
}

fn project([x, y, z, a, b]: Point, view: usize) -> Point {
    // Blender X is anatomical left, -Y anterior. Positive depth faces
    // the camera. The two lateral projections stop at the sagittal plane.
    let (u, d) = match view {
        0 => (y, x),
        1 => (-y, -x),
        2 => (x, -y),
        3 => (-x, y),
        _ => unreachable!(),
    };
    [u + WIDTH as f32 / 2., TOP - z, d, a, b]
}

fn span(a: f32, b: f32, c: f32, bound: usize) -> std::ops::Range<usize> {
    let start = (a.min(b).min(c) - 0.5).ceil() as usize;
    let end = (a.max(b).max(c) + 0.5).floor() as usize;
    start.min(bound)..end.min(bound)
}

fn planes<const N: usize>(mesh: &Mesh, view: usize) -> [Vec<i16>; N] {
    let projected: Vec<_> = mesh.points.iter().map(|&p| project(p, view)).collect();
    let mut zbuf = vec![f32::NEG_INFINITY; PIXELS];
    let mut out = std::array::from_fn(|_| vec![MISSING; PIXELS]);
    for face in &mesh.faces {
        let [a, b, c] = face.map(|i| projected[i]);
        if view < 2 && a[2].max(b[2]).max(c[2]) < 0. {
            continue;
        }
        let (ux, uy, vx, vy) = (b[0] - a[0], b[1] - a[1], c[0] - a[0], c[1] - a[1]);
        let det = ux * vy - uy * vx;
        if det.abs() < 1e-9 {
            continue;
        }
        let xs = span(a[0], b[0], c[0], WIDTH);
        for y in span(a[1], b[1], c[1], HEIGHT) {
            let dy = y as f32 + 0.5 - a[1];
            for x in xs.clone() {
                let dx = x as f32 + 0.5 - a[0];
                let u = (dx * vy - dy * vx) / det;
                let v = (dy * ux - dx * uy) / det;
                if u < -1e-6 || v < -1e-6 || u + v > 1.000001 {
                    continue;
                }
                let at = |i: usize| a[i] + u * (b[i] - a[i]) + v * (c[i] - a[i]);
                let depth = at(2);
                let index = y * WIDTH + x;
                if depth <= zbuf[index] || (view < 2 && depth < 0.) {
                    continue;
                }
                zbuf[index] = depth;
                for (k, plane) in out.iter_mut().enumerate() {
                    let value = (at(k + 2) * SCALE).round();
                    assert!(value > MISSING as f32 && value <= i16::MAX as f32);
                    plane[index] = value as i16;
                }
            }
        }
    }
    out
}

fn bake(src: &Path, dest: &Path) {
    let rigid = Mesh::read(&src.join("bones.mesh"));
    let muscle = Mesh::read(&src.join("muscle.mesh"));
    let mut index = Vec::new();
    fs::create_dir(dest).expect("Choose a new private folder");
    for view in 0..4 {
        let [bones] = planes(&rigid, view);
        let [tissue] = planes(&muscle, view);
        for pct in 12..=32 {
            let [skin, near, travel] =
                planes(&Mesh::read(&src.join(format!("skin-{pct}.mesh"))), view);
            let [fat, thickness] = planes(&Mesh::read(&src.join(format!("fat-{pct}.mesh"))), view);
            let file = format!("legs-{}-{pct}.bin", view);
            let raw = grid::encode([&bones, &tissue, &skin, &near, &travel, &fat, &thickness]);
            let encoded = encode(&raw, &[]).expect("Encode projections");
            assert_eq!(decode(&encoded, grid::BYTES).unwrap(), raw);
            index.extend(Sha256::digest(&raw));
            println!("{file} {} bytes", encoded.len());
            fs::write(dest.join(file), encoded).unwrap();
        }
    }
    println!("Index {:x}", Sha256::digest(&index));
    fs::write(dest.join("legs.bin"), index).unwrap();
}

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(
        args.len(),
        3,
        "Supply the measured and output folders under .local"
    );
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.local")
        .canonicalize()
        .unwrap();
    let src = Path::new(&args[1]).canonicalize().unwrap();
    let dest = Path::new(&args[2]);
    assert!(
        src.starts_with(&base)
            && dest
                .parent()
                .unwrap()
                .canonicalize()
                .unwrap()
                .starts_with(base)
    );
    bake(&src, dest);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn front_hit_carries_only_its_own_attributes() {
        let tri = |x: f32, gap: f32| {
            [
                [x, 0., TOP, gap, 2.],
                [x, 2., TOP, gap + 2., 4.],
                [x, 0., TOP - 2., gap, 2.],
            ]
        };
        let m = Mesh {
            points: [tri(4., 6.), tri(1., 10.)].concat(),
            faces: vec![[0, 1, 2], [3, 5, 4]],
        };
        let [depth, gap, travel] = planes(&m, 0);
        let i = WIDTH / 2;
        assert_eq!([depth[i], gap[i], travel[i]], [64, 104, 40]);
        assert_eq!(depth[i - 1], MISSING);
        assert_eq!(planes::<1>(&m, 1)[0][i - 1], MISSING);
    }

    #[test]
    fn mirrored_views_keep_anatomical_axes() {
        let p = [80., -22., 350., 0., 0.];
        assert_eq!(project(p, 0)[..3], [210., 622., 80.]);
        assert_eq!(project(p, 1)[..3], [254., 622., -80.]);
        assert_eq!(project(p, 2)[..3], [312., 622., 22.]);
        assert_eq!(project(p, 3)[..3], [152., 622., -22.]);
    }
}
