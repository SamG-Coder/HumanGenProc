mod groom;
use groom::{Pool, Settings};
use std::{
    io::{Cursor, Read},
    path::Path,
};

struct Data(Cursor<Vec<u8>>);
impl Data {
    fn file(folder: &Path, name: &str) -> Self {
        Self(Cursor::new(
            std::fs::read(folder.join(format!("{name}.bin"))).unwrap(),
        ))
    }
    fn word(&mut self) -> u32 {
        let mut bytes = [0; 4];
        self.0.read_exact(&mut bytes).unwrap();
        u32::from_le_bytes(bytes)
    }
    fn float(&mut self) -> f32 {
        f32::from_bits(self.word())
    }
    fn vectors(&mut self, n: usize) -> Vec<[f32; 3]> {
        (0..n)
            .map(|_| std::array::from_fn(|_| self.float()))
            .collect()
    }
    fn pool(&mut self, n: usize, k: usize) -> Pool {
        assert_eq!(self.word() as usize, n);
        assert_eq!(self.word() as usize, k);
        let mut anchors = vec![[0; 3]; n];
        for axis in 0..3 {
            for tri in &mut anchors {
                tri[axis] = self.word();
            }
        }
        Pool {
            anchors,
            weights: self.vectors(n),
            rank: (0..n).map(|_| self.float()).collect(),
            maturity: (0..n).map(|_| self.float()).collect(),
            points: k,
            local: self.vectors(n * k),
            radius: (0..n * k).map(|_| self.float()).collect(),
        }
    }
    fn end(self) {
        assert_eq!(self.0.position() as usize, self.0.get_ref().len());
    }
}

fn main() {
    let arg = std::env::args_os()
        .nth(1)
        .expect("expected private directory");
    let dir = Path::new(&arg);
    let mut source = Data::file(dir, "guides");
    let rows: Vec<_> = include_str!("../../research/hair.csv")
        .lines()
        .skip(1)
        .map(|row| {
            let columns: Vec<_> = row.split(',').collect();
            let num = |i: usize| columns[i].parse::<usize>().unwrap();
            (columns[0], num(2), source.pool(num(1), num(3)))
        })
        .collect();
    source.end();
    assert_eq!(rows.len(), 22);
    println!("scenario,region,curves,points,max_position_mm,max_root_mm,max_radius_mm");
    let mut rest = None;
    for scenario in ["rest", "walk", "dense", "off"] {
        let mut data = Data::file(dir, scenario);
        let vertices = data.word() as usize;
        assert_eq!(vertices, 134709);
        let skin = data.vectors(vertices);
        if let Some(ref saved) = rest {
            assert_ne!(&skin, saved);
        } else {
            rest = Some(skin.clone());
        }
        for (name, active, pool) in &rows {
            let s = Settings {
                amount: data.float(),
                coarse: data.float(),
                length: data.float(),
                diameter: data.float(),
            };
            let n = data.word() as usize;
            assert_eq!(
                n,
                match scenario {
                    "dense" => pool.rank.len(),
                    "off" => 0,
                    _ => *active,
                }
            );
            let curves = pool.evaluate(&skin, s).unwrap();
            assert_eq!(curves.ids.len(), n, "{scenario} {name}");
            let count = n * pool.points;
            let mut worst = 0f64;
            let mut root = 0f64;
            for (j, (a, b)) in data
                .vectors(count)
                .iter()
                .zip(&curves.positions)
                .enumerate()
            {
                let err = (0..3)
                    .map(|i| (f64::from(a[i]) - f64::from(b[i])).powi(2))
                    .sum::<f64>()
                    .sqrt();
                assert!(err.is_finite());
                worst = worst.max(err);
                if j % pool.points == 0 {
                    root = root.max(err);
                }
            }
            let mut radius = 0f32;
            for r in curves.radii {
                let diff = (r - data.float()).abs();
                assert!(diff.is_finite());
                radius = radius.max(diff);
            }
            println!("{scenario},{name},{n},{count},{worst},{root},{radius}");
            assert!(worst < 0.001 && radius < 1e-6);
        }
        data.end();
    }
}
