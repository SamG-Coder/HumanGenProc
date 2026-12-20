/// Source units are millimetres in the shared skin and groom object space.
type V = [f32; 3];

#[derive(Debug)]
pub struct Pool {
    pub anchors: Vec<[u32; 3]>,
    pub weights: Vec<V>,
    pub rank: Vec<f32>,
    pub maturity: Vec<f32>,
    pub points: usize,
    pub local: Vec<V>,
    pub radius: Vec<f32>,
}

#[derive(Clone, Copy)]
pub struct Settings {
    pub amount: f32,
    pub coarse: f32,
    pub length: f32,
    pub diameter: f32,
}

fn scale(v: V, t: f32) -> V {
    v.map(|x| x * t)
}
fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
fn cross([x, y, z]: V, [u, v, w]: V) -> V {
    [y * w - z * v, z * u - x * w, x * v - y * u]
}
fn unit(v: V) -> Result<V, &'static str> {
    let squared = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if squared < 1e-35 || !squared.is_finite() {
        return Err("degenerate triangle");
    }
    Ok(scale(v, 1. / squared.sqrt()))
}
fn combine([a, b, c]: [V; 3], [x, y, z]: V) -> V {
    add(add(scale(a, x), scale(b, y)), scale(c, z))
}

pub struct Curves {
    pub ids: Vec<usize>,
    pub positions: Vec<V>,
    pub radii: Vec<f32>,
}

impl Pool {
    pub fn evaluate(&self, skin: &[V], s: Settings) -> Result<Curves, &'static str> {
        if !(0.0..=100.).contains(&s.amount)
            || !(0.0..=100.).contains(&s.coarse)
            || !(0.1..=2.).contains(&s.length)
            || !(0.2..=2.).contains(&s.diameter)
        {
            return Err("invalid controls");
        }
        let n = self.anchors.len();
        if self.points < 2
            || n.checked_mul(self.points) != Some(self.local.len())
            || self.local.len() != self.radius.len()
            || self.weights.len() != n
            || self.rank.len() != n
            || self.maturity.len() != n
        {
            return Err("inconsistent pool");
        }
        let mut out = Curves {
            ids: Vec::new(),
            positions: Vec::new(),
            radii: Vec::new(),
        };
        for i in 0..n {
            if ![self.rank[i], self.maturity[i]]
                .iter()
                .all(|v| (0.0..=100.).contains(v))
            {
                return Err("invalid guide attribute");
            }
            if self.rank[i] > s.amount {
                continue;
            }
            let indices = self.anchors[i].map(|j| j as usize);
            let weights = self.weights[i];
            if indices.iter().any(|j| *j >= skin.len())
                || !weights.iter().all(|w| (-1e-5..=1.00001).contains(w))
                || (weights.iter().sum::<f32>() - 1.).abs() > 1e-5
            {
                return Err("invalid anchor");
            }
            let p = indices.map(|j| skin[j]);
            let root = combine(p, weights);
            let u = unit(add(p[1], scale(p[0], -1.)))?;
            let z = unit(cross(u, add(p[2], scale(p[0], -1.))))?;
            let y = cross(z, u);
            let fine = self.maturity[i] > s.coarse;
            let length = s.length * if fine { 1. - 0.86 } else { 1. };
            let thick = s.diameter * if fine { 1. - 0.65 } else { 1. };
            out.ids.push(i);
            for j in i * self.points..(i + 1) * self.points {
                let point = add(root, scale(combine([u, y, z], self.local[j]), length));
                let r = self.radius[j] * thick;
                if !point.iter().all(|x| x.is_finite()) || !r.is_finite() || r < 0. {
                    return Err("invalid guide point");
                }
                out.positions.push(point);
                out.radii.push(r);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pool() -> Pool {
        Pool {
            anchors: vec![[0, 1, 2]],
            weights: vec![[0.5, 0.25, 0.25]],
            rank: vec![50.],
            maturity: vec![50.],
            points: 2,
            local: vec![[0.; 3], [1., 0., 2.]],
            radius: vec![1., 0.5],
        }
    }
    const S: Settings = Settings {
        amount: 50.,
        coarse: 50.,
        length: 1.,
        diameter: 1.,
    };
    const SKIN: [V; 3] = [[0.; 3], [4., 0., 0.], [0., 4., 0.]];
    #[test]
    fn threshold_and_deformation() {
        let p = pool();
        let a = p.evaluate(&SKIN, S).unwrap();
        assert_eq!(a.ids, [0]);
        assert_eq!(a.positions, [[1., 1., 0.], [2., 1., 2.]]);
        let rot = |[x, y, z]: V| [z + 1., x, y];
        let b = p.evaluate(&SKIN.map(rot), S).unwrap();
        assert_eq!(
            b.positions,
            a.positions.into_iter().map(rot).collect::<Vec<_>>()
        );
        assert!(
            p.evaluate(&SKIN, Settings { amount: 49., ..S })
                .unwrap()
                .ids
                .is_empty()
        );
    }
    #[test]
    fn fine_scale() {
        let x = pool()
            .evaluate(
                &SKIN,
                Settings {
                    coarse: 49.,
                    length: 2.,
                    diameter: 2.,
                    ..S
                },
            )
            .unwrap();
        assert!((x.positions[1][2] - 0.56).abs() < 1e-6);
        assert!((x.radii[1] - 0.35).abs() < 1e-6);
    }
    #[test]
    fn fail_closed() {
        let p = pool();
        assert!(p.evaluate(&SKIN[..2], S).is_err());
        assert!(p.evaluate(&[[0.; 3]; 3], S).is_err());
        assert!(
            p.evaluate(
                &SKIN,
                Settings {
                    length: f32::NAN,
                    ..S
                }
            )
            .is_err()
        );
    }
}
