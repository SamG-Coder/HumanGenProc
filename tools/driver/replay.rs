//! Offline scalar replay of a restricted, topologically ordered driver program.
use std::{collections::HashSet, env, fs};
type Result<T> = std::result::Result<T, String>;

fn scalar(s: &str) -> Result<f64> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("invalid number {s}"))
}
enum Op {
    Const(f64),
    Ref(usize),
    Unary(fn(f64) -> f64),
    Binary(fn(f64, f64) -> f64),
}
struct Driver {
    ops: Vec<Op>,
    keys: Vec<(f64, f64)>,
}
impl Driver {
    fn parse(text: &str, slots: usize) -> Result<Self> {
        let (expr, keys) = text.split_once('|').ok_or("missing delimiter")?;
        let mut ops = Vec::new();
        for s in expr.split_whitespace() {
            ops.push(match s {
                "neg" => Op::Unary(|v| -v),
                "abs" => Op::Unary(f64::abs),
                "sin" => Op::Unary(f64::sin),
                "radians" => Op::Unary(f64::to_radians),
                "+" => Op::Binary(|a, b| a + b),
                "-" => Op::Binary(|a, b| a - b),
                "*" => Op::Binary(|a, b| a * b),
                "/" => Op::Binary(|a, b| a / b),
                "min" => Op::Binary(f64::min),
                "max" => Op::Binary(f64::max),
                _ if s.starts_with('@') => Op::Ref(
                    s[1..]
                        .parse::<usize>()
                        .ok()
                        .filter(|&v| v < slots)
                        .ok_or("unresolved dependency")?,
                ),
                _ => Op::Const(scalar(s)?),
            });
        }
        let nums = keys
            .split_whitespace()
            .map(scalar)
            .collect::<Result<Vec<_>>>()?;
        if nums.len() % 2 != 0 {
            return Err("missing ordinate".into());
        }
        let keys: Vec<_> = nums.chunks_exact(2).map(|v| (v[0], v[1])).collect();
        if keys.windows(2).any(|p| p[0].0 >= p[1].0) {
            return Err("unordered knots".into());
        }
        Ok(Self { ops, keys })
    }
    fn evaluate(&self, values: &[f64]) -> Result<f64> {
        let mut stack = Vec::<f64>::new();
        for op in &self.ops {
            let mut pop = || stack.pop().ok_or("stack underflow");
            let v = match *op {
                Op::Const(c) => c,
                Op::Ref(i) => *values.get(i).ok_or("missing input")?,
                Op::Unary(f) => f(pop()?),
                Op::Binary(f) => {
                    let b = pop()?;
                    f(pop()?, b)
                }
            };
            if !v.is_finite() {
                return Err("nonfinite arithmetic".into());
            }
            stack.push(v);
        }
        if stack.len() != 1 {
            return Err("unbalanced expression".into());
        }
        let x = stack[0];
        let k = &self.keys;
        if k.is_empty() {
            return Ok(x);
        }
        let j = k.partition_point(|p| p.0 < x);
        if j == 0 {
            return Ok(k[0].1);
        }
        if j == k.len() {
            return Ok(k[j - 1].1);
        }
        let ((a, u), (b, v)) = (k[j - 1], k[j]);
        Ok(u + (v - u) * ((x - a) / (b - a)))
    }
}

struct Control<'a> {
    name: &'a str,
    min: f64,
    max: f64,
}
fn replay(program: &str) -> Result<()> {
    let mut controls = Vec::new();
    let mut drivers = Vec::new();
    let mut names = HashSet::new();
    let mut frames = HashSet::new();
    let mut failed = 0;
    let mut counts = [0u32; 3];
    let mut maxima = [0.0f64; 3];
    for line in program.lines() {
        if let Some(expr) = line.strip_prefix("D ") {
            if !frames.is_empty() {
                return Err("unexpected driver after samples".into());
            }
            let (kind, expr) = expr.split_once(' ').ok_or("missing kind")?;
            let kind = match kind {
                "rotation_euler" => 0,
                "location" => 1,
                "aux" => 2,
                _ => return Err("unknown target type".into()),
            };
            counts[kind] += 1;
            drivers.push((kind, Driver::parse(expr, controls.len() + drivers.len())?));
            continue;
        }
        let fields = line.split_whitespace().collect::<Vec<_>>();
        match fields.as_slice() {
            ["C", name, "deg" | "mm" | "fraction", lo, hi]
                if drivers.is_empty() && names.insert(*name) =>
            {
                controls.push(Control {
                    name,
                    min: scalar(lo)?,
                    max: scalar(hi)?,
                });
            }
            ["F", frame, samples @ ..]
                if ["1", "35", "105", "210", "240", "255", "273", "310", "450"].contains(frame)
                    && frames.insert(*frame)
                    && controls.len() == 165
                    && drivers.len() == 549
                    && samples.len() == 714 =>
            {
                let source = samples
                    .iter()
                    .map(|s| scalar(s))
                    .collect::<Result<Vec<_>>>()?;
                let mut values = source[..165].to_vec();
                for (c, &v) in controls.iter().zip(&values) {
                    if v < c.min - 1e-5 || v > c.max + 1e-5 {
                        return Err(format!("{} outside limits at {frame}", c.name));
                    }
                }
                let mut worst = 0f64;
                let mut n = 0;
                for (i, (kind, d)) in drivers.iter().enumerate() {
                    let v = d.evaluate(&values)?;
                    let reference = source[165 + i];
                    let error = (v - reference).abs();
                    worst = worst.max(error);
                    maxima[*kind] = maxima[*kind].max(error);
                    if error > 1e-5 + reference.abs() * 1e-6 {
                        if n < 3 {
                            eprintln!("frame {frame} channel {i}: {v} vs {reference}")
                        }
                        n += 1;
                    }
                    values.push(v);
                }
                failed += n;
                println!("frame {frame} max_abs {worst:.9} failed {n}");
            }
            _ => return Err("unknown record, control, or frame layout".into()),
        }
    }
    println!("maxima [Euler radians, local mm, auxiliary] {maxima:?}");
    if counts != [337, 92, 120] {
        return Err("unexpected driver composition".into());
    }
    if frames.len() != 9 || failed != 0 {
        return Err(format!("{} frames, {failed} mismatches", frames.len()));
    }
    Ok(())
}
fn main() -> Result<()> {
    let path = env::args().nth(1).ok_or("provide program.txt")?;
    replay(&fs::read_to_string(path).map_err(|e| e.to_string())?)
}
#[test]
fn arithmetic() {
    let d = Driver::parse("@0 2 * neg 10 + 90 radians sin * |", 1).unwrap();
    assert_eq!(d.evaluate(&[3.]).unwrap(), 4.);
}
#[test]
fn curve() {
    let d = Driver::parse("@0 | 1 3 2 5", 1).unwrap();
    for (x, y) in [(-1., 3.), (1.5, 4.), (4., 5.)] {
        assert_eq!(d.evaluate(&[x]).unwrap(), y);
    }
}
#[test]
fn bad_data() {
    for expr in ["@1 |", "oops |", "NaN |", "1 | 1 2 1 3"] {
        assert!(Driver::parse(expr, 1).is_err())
    }
    for expr in ["1 0 / |", "1 + |", "1 2 |"] {
        assert!(Driver::parse(expr, 1).unwrap().evaluate(&[]).is_err())
    }
}
