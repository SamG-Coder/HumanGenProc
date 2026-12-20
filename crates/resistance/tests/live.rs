use human_resistance::{Point, solve_mm};
use std::io::{Cursor, Read};

fn word(f: &mut Cursor<Vec<u8>>) -> u32 {
    let mut buf = [0; 4];
    f.read_exact(&mut buf).unwrap();
    u32::from_le_bytes(buf)
}
fn points(f: &mut Cursor<Vec<u8>>, n: usize) -> Vec<Point> {
    (0..n)
        .map(|_| std::array::from_fn(|_| f32::from_bits(word(f))))
        .collect()
}

#[test]
#[ignore = "requires tools/resistance/extract.py outputs"]
fn live_graph() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/resistance");
    for (frame, fat) in [(240, 12), (53, 12), (159, 12), (53, 18), (159, 32)] {
        let mut file = Cursor::new(std::fs::read(dir.join(format!("{frame}-{fat}.bin"))).unwrap());
        let n = word(&mut file) as usize;
        let l = word(&mut file) as usize;
        let p = word(&mut file) as usize;
        assert_eq!((n, l, p), (145042, 869868, 289928));
        let posed = points(&mut file, n);
        let reference = points(&mut file, n);
        let corners: Vec<_> = (0..l).map(|_| word(&mut file)).collect();
        let mut index = 0;
        let faces: Vec<_> = (0..p)
            .map(|_| {
                let start = index;
                index += word(&mut file) as usize;
                &corners[start..index]
            })
            .collect();
        assert_eq!(index, l);
        for weight in [0.68, 1.] {
            let observed = points(&mut file, n);
            let solved = solve_mm(&reference, &posed, &faces, weight).unwrap();
            let mut errors = Vec::new();
            for (a, b) in solved.iter().zip(&observed) {
                let e = a
                    .iter()
                    .zip(b)
                    .map(|(x, y)| (x - y).powi(2))
                    .sum::<f32>()
                    .sqrt();
                errors.push(e);
            }
            errors.sort_by(f32::total_cmp);
            println!(
                "frame {frame} fat {fat} weight {weight} p99={} max={} mm",
                errors[n * 99 / 100],
                errors[n - 1]
            );
            assert!(errors[n - 1] < 0.001);
        }
        assert_eq!(file.position() as usize, file.get_ref().len());
    }
}
