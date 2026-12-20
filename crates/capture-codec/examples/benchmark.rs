//! Run from the workspace root with
//! cargo run --release -p human-capture-codec --example benchmark -- .local/uncompressed/bake .local/fat
//! Inputs stay local. Every measured decode is compared with the original.
#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    native::run();
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use human_assembly::editable;
    use human_capture_codec::{Kind, Segment, decode, encode};
    use serde_json::Value;
    use std::{
        env, fs,
        path::Path,
        time::{Duration, Instant},
    };

    #[derive(Default)]
    struct Stats {
        files: usize,
        raw: usize,
        generic: usize,
        coded: usize,
        encode: Duration,
        decode: Duration,
        plain: Duration,
    }

    impl Stats {
        fn add(&mut self, raw: &[u8], layout: &[Segment]) {
            let generic = lz4_flex::block::compress(raw);
            let start = Instant::now();
            let coded = encode(raw, layout).unwrap();
            self.encode += start.elapsed();
            self.files += 1;
            self.raw += raw.len();
            self.generic += generic.len();
            self.coded += coded.len();
            for (plain, total) in [(true, &mut self.plain), (false, &mut self.decode)] {
                let mut timings = [Duration::ZERO; 3];
                for timing in &mut timings {
                    let start = Instant::now();
                    let decoded = if plain {
                        let mut out = vec![0; raw.len()];
                        let n = lz4_flex::block::decompress_into(&generic, &mut out).unwrap();
                        assert_eq!(n, raw.len());
                        out
                    } else {
                        decode(&coded, raw.len()).unwrap()
                    };
                    *timing = start.elapsed();
                    assert!(decoded == raw);
                }
                timings.sort();
                *total += timings[1];
            }
        }
        fn show(&self, label: &str) {
            let speed = |d: Duration| self.raw as f64 / d.as_secs_f64() / 1e6;
            println!(
                "{label}: {} files, raw {} LZ4 {} capture {} ({:.2}% raw), encode {:.1} MB/s, median decode {:.1} MB/s ({:.1} ms) vs LZ4 {:.1} MB/s",
                self.files,
                self.raw,
                self.generic,
                self.coded,
                self.coded as f64 / self.raw as f64 * 100.,
                speed(self.encode),
                speed(self.decode),
                self.decode.as_secs_f64() * 1000.,
                speed(self.plain)
            );
        }
    }

    fn number(v: &Value) -> usize {
        v.as_u64().unwrap() as usize
    }

    pub fn run() {
        let mut dirs = env::args_os().skip(1);
        let root = dirs
            .next()
            .expect("pass path to uncompressed bake directory");
        let bake = Path::new(&root);
        let sample = env::var_os("CAPTURE_SAMPLE").is_some();
        for lod in ["full", "viewport"] {
            let manifest: Value =
                serde_json::from_slice(&fs::read(bake.join(format!("{lod}.json"))).unwrap())
                    .unwrap();
            let mut stats = Stats::default();
            for (i, chunk) in manifest["chunks"].as_array().unwrap().iter().enumerate() {
                if sample && ![1, 16, 20].contains(&i) {
                    continue;
                }
                let raw = fs::read(bake.join(format!("{lod}-{i:03}.bin"))).unwrap();
                let mut layout = vec![];
                let mut offset = 0;
                for p in chunk["pages"].as_array().unwrap() {
                    let v = number(&p["vertices"]) * 24;
                    let t = number(&p["triangles"]) * 6;
                    layout.push(Segment {
                        offset,
                        len: v,
                        kind: Kind::Vertex,
                    });
                    layout.push(Segment {
                        offset: offset + v,
                        len: t,
                        kind: Kind::Index16,
                    });
                    offset += v + t.next_multiple_of(4);
                }
                assert_eq!(offset, raw.len());
                stats.add(&raw, &layout);
            }
            stats.show(lod);
        }
        let mut edit = Stats::default();
        let raw = fs::read(bake.join("edit.bin")).unwrap();
        let body = editable::load(raw.as_slice()).unwrap();
        let layout: Vec<_> = editable::layout(&body)
            .into_iter()
            .map(|(offset, len, triple)| Segment {
                offset,
                len,
                kind: if triple {
                    Kind::Position
                } else {
                    Kind::Index32
                },
            })
            .collect();
        edit.add(&raw, &layout);
        edit.show("edit");
        if let Some(fat) = dirs.next() {
            let mut stats = Stats::default();
            for n in 13..=if sample { 13 } else { 32 } {
                let raw = fs::read(Path::new(&fat).join(format!("{n}.bin"))).unwrap();
                stats.add(
                    &raw,
                    &[Segment {
                        offset: 0,
                        len: raw.len(),
                        kind: Kind::Position,
                    }],
                );
            }
            stats.show("fat");
        }
    }
}
