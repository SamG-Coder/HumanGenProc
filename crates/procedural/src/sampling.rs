//! Procedural sampling with PCG XSL RR 128/64 and NumPy-compatible seed
//! expansion. Distribution parameters and bit order follow NumPy Generator
//! 2.5. We derive the ziggurat tables analytically at first use. This
//! targets the guides' stored f32 precision. The last few bits of an
//! f64 variate can differ from a lookup in the reference tables.
//! <https://numpy.org/doc/stable/reference/random/bit_generators/pcg64.html>
//! <https://github.com/numpy/numpy/tree/v2.5.3/numpy/random/src/distributions>

use std::sync::LazyLock;

const STEP: u128 = 0x2360_ed05_1fc6_5da4_4385_df64_9fcc_f645;
const NORMAL_EDGE: f64 = 3.654_152_885_361_009;
const EXP_EDGE: f64 = 7.697_117_470_131_05;

// Marsaglia and Tsang's ziggurat. The tail and its rectangle determine
// the common strip area A. Moving inwards from the outer boundary x,
// the next height is f(x) + A/x. Invert f to recover the next boundary.
#[derive(Clone, Copy, Default)]
struct Strip {
    step: f64,
    height: f64,
    inner: u64,
}

fn strips(normal: bool) -> [Strip; 256] {
    let (edge, area, bits) = if normal {
        // A = R exp(-R²/2) + sqrt(pi/2) erfc(R/sqrt(2)).
        (NORMAL_EDGE, 0.004_928_673_233_974_655, 52)
    } else {
        (EXP_EDGE, (EXP_EDGE + 1.) * (-EXP_EDGE).exp(), 53)
    };
    let scale = (1_u64 << bits) as f64;
    let density = |x: f64| {
        if normal {
            (-0.5 * x * x).exp()
        } else {
            (-x).exp()
        }
    };
    let mut grid = [Strip::default(); 256];
    let base = area / density(edge);
    grid[0] = Strip {
        step: base / scale,
        height: 1.,
        inner: (scale * edge / base) as u64,
    };
    let mut x = edge;
    for i in (1..256).rev() {
        let height = density(x);
        let y = height + area / x;
        let next = if i == 1 {
            0.
        } else if normal {
            (-2. * y.ln()).sqrt()
        } else {
            -y.ln()
        };
        grid[i] = Strip {
            step: x / scale,
            height,
            inner: (scale * next / x) as u64,
        };
        x = next;
    }
    grid
}

static NORMAL: LazyLock<[Strip; 256]> = LazyLock::new(|| strips(true));
static EXPONENTIAL: LazyLock<[Strip; 256]> = LazyLock::new(|| strips(false));

#[derive(Clone)]
pub struct Rng {
    state: u128,
    increment: u128,
    // A permutation consumes the low 32 bits first. Its spare high half
    // survives any intervening 64-bit calls, including normal draws.
    spare: Option<u32>,
}

// M. E. O'Neill's fixed-entropy seed sequence with four 32-bit lanes.
// NumPy SeedSequence reads the seed least significant word first.
// <https://numpy.org/doc/stable/reference/random/parallel.html>
fn seed_pair(seed: u64) -> (u128, u128) {
    fn stir(mut key: u32, factor: u32) -> impl FnMut(u32) -> u32 {
        move |value| {
            let keyed = value ^ key;
            key = key.wrapping_mul(factor);
            let x = keyed.wrapping_mul(key);
            x ^ (x >> 16)
        }
    }
    let mut mix = stir(0x43b0_d7e5, 0x931e_8875);
    let mut lanes = [seed as u32, (seed >> 32) as u32, 0, 0].map(&mut mix);
    for src in 0..4 {
        let value = lanes[src];
        for (dst, lane) in lanes.iter_mut().enumerate() {
            if dst != src {
                let a = lane.wrapping_mul(0xca01_f9dd);
                let b = mix(value).wrapping_mul(0x4973_f715);
                let combined = a.wrapping_sub(b);
                *lane = combined ^ (combined >> 16);
            }
        }
    }
    let mut extract = stir(0x8b51_f9dd, 0x58f3_8ded);
    let mut pair = || {
        let [a, b, c, d] = lanes.map(&mut extract).map(u128::from);
        (b << 96) | (a << 64) | (d << 32) | c
    };
    (pair(), pair())
}

impl Default for Rng {
    fn default() -> Self {
        Self::new()
    }
}

impl Rng {
    /// Start the strand recipe from its original seed, 511.
    pub fn new() -> Self {
        Self::seed(511)
    }

    /// Equivalent to NumPy default_rng for one unsigned integer seed.
    pub fn seed(seed: u64) -> Self {
        let (initial, stream) = seed_pair(seed);
        let increment = (stream << 1) | 1;
        let state = initial
            .wrapping_add(increment)
            .wrapping_mul(STEP)
            .wrapping_add(increment);
        Self {
            state,
            increment,
            spare: None,
        }
    }

    /// Body generation can run independently of the four lash and two
    /// brow passes. The test below checks the offset against that draw order.
    pub fn body() -> Self {
        let mut rng = Self::new();
        rng.advance(27_443);
        rng
    }

    /// Skip whole 64-bit draws by squaring the affine step modulo 2^128.
    /// This also discards any pending 32-bit half, as PCG64.advance does.
    pub fn advance(&mut self, mut draws: u64) {
        self.spare = None;
        let (mut mul, mut add) = (STEP, self.increment);
        while draws != 0 {
            if draws & 1 != 0 {
                self.state = self.state.wrapping_mul(mul).wrapping_add(add);
            }
            add = add.wrapping_mul(mul.wrapping_add(1));
            mul = mul.wrapping_mul(mul);
            draws >>= 1;
        }
    }

    #[inline]
    fn word(&mut self) -> u64 {
        self.state = self.state.wrapping_mul(STEP).wrapping_add(self.increment);
        let hi = (self.state >> 64) as u64;
        (hi ^ self.state as u64).rotate_right((hi >> 58) as u32)
    }

    fn half_word(&mut self) -> u32 {
        if let Some(hi) = self.spare.take() {
            return hi;
        }
        let word = self.word();
        self.spare = Some((word >> 32) as u32);
        word as u32
    }

    /// Single uniform index in 0..n for a positive 32-bit n.
    /// Generator.choice uses Lemire's
    /// multiply-high method, whereas permutation uses bit masks.
    pub fn choice(&mut self, n: usize) -> usize {
        let width = u32::try_from(n).expect("choice range fits 32 bits");
        assert!(width > 0);
        if width == 1 {
            return 0;
        }
        let threshold = width.wrapping_neg() % width;
        loop {
            let product = u64::from(width) * u64::from(self.half_word());
            if product as u32 >= threshold {
                return (product >> 32) as usize;
            }
        }
    }

    pub fn permutation(&mut self, n: usize) -> Vec<usize> {
        assert!(u32::try_from(n).is_ok());
        let mut order: Vec<_> = (0..n).collect();
        for end in (1..n).rev() {
            let mask = u32::MAX >> (end as u32).leading_zeros();
            loop {
                let j = (self.half_word() & mask) as usize;
                if j <= end {
                    order.swap(j, end);
                    break;
                }
            }
        }
        order
    }

    pub fn random(&mut self) -> f64 {
        (self.word() >> 11) as f64 * (1. / (1_u64 << 53) as f64)
    }

    pub fn normal(&mut self) -> f64 {
        self.sample::<true>(&NORMAL)
    }

    pub fn exponential(&mut self) -> f64 {
        self.sample::<false>(&EXPONENTIAL)
    }

    fn sample<const GAUSSIAN: bool>(&mut self, grid: &[Strip; 256]) -> f64 {
        loop {
            let word = self.word();
            let (layer, fraction) = if GAUSSIAN {
                (word as u8, (word >> 9) & ((1 << 52) - 1))
            } else {
                ((word >> 3) as u8, word >> 11)
            };
            let i = layer as usize;
            let strip = grid[i];
            let x = strip.step * fraction as f64;
            let signed = if GAUSSIAN && word & 256 != 0 { -x } else { x };
            if fraction < strip.inner {
                return signed;
            }
            if i == 0 {
                if !GAUSSIAN {
                    return EXP_EDGE - (-self.random()).ln_1p();
                }
                loop {
                    let excess = (-1. / NORMAL_EDGE) * (-self.random()).ln_1p();
                    let log_height = -(-self.random()).ln_1p();
                    if 2. * log_height > excess * excess {
                        let tail = NORMAL_EDGE + excess;
                        return if fraction & 256 == 0 { tail } else { -tail };
                    }
                }
            }
            let boundary = if GAUSSIAN { -0.5 * x * x } else { -x };
            let y = strip.height + (grid[i - 1].height - strip.height) * self.random();
            if y < boundary.exp() {
                return signed;
            }
        }
    }

    // Marsaglia and Tsang's gamma sampler for the eyebrow shapes (> 1).
    fn gamma(&mut self, shape: f64) -> f64 {
        assert!(shape.is_finite() && shape > 1.);
        let d = shape - 1. / 3.;
        let scale = 1. / (9. * d).sqrt();
        loop {
            let z = self.normal();
            let t = 1. + z * scale;
            if t <= 0. {
                continue;
            }
            let v = t * t * t;
            let u = self.random();
            let zz = z * z;
            if u < 1. - 0.0331 * zz * zz || u.ln() < 0.5 * zz + d * (1. - v + v.ln()) {
                return d * v;
            }
        }
    }

    /// Both shapes must exceed one, as they do for each brow band.
    pub fn beta(&mut self, a: f64, b: f64) -> f64 {
        let x = self.gamma(a);
        x / (x + self.gamma(b))
    }

    /// Zero density consumes no draws, even for entire masked regions.
    pub fn poisson(&mut self, rate: f64) -> usize {
        if rate == 0. {
            return 0;
        }
        assert!(rate.is_finite() && rate > 0.);
        if rate >= 10. {
            return self.large_poisson(rate);
        }
        let stop = (-rate).exp();
        let mut product = self.random();
        let mut n = 0;
        while product > stop {
            n += 1;
            product *= self.random();
        }
        n
    }

    // Hörmann's transformed rejection method for larger triangles.
    fn large_poisson(&mut self, rate: f64) -> usize {
        let b = 0.931 + 2.53 * rate.sqrt();
        let a = 0.02483 * b - 0.059;
        let squeeze = 0.9277 - 3.6224 / (b - 2.);
        let inv_alpha = 1.1239 + 1.1328 / (b - 3.4);
        loop {
            let u = self.random() - 0.5;
            let v = self.random();
            let margin = 0.5 - u.abs();
            let k = (rate + (2. * a / margin + b) * u + 0.43).floor();
            if margin >= 0.07 && v <= squeeze {
                return k as usize;
            }
            if k < 0. || (margin < 0.013 && v > margin) {
                continue;
            }
            let log_mass = k * rate.ln() - rate - log_factorial(k);
            if v.ln() + inv_alpha.ln() - (a / (margin * margin) + b).ln() <= log_mass {
                return k as usize;
            }
        }
    }

    pub fn randoms(&mut self, n: usize) -> Vec<f64> {
        (0..n).map(|_| self.random()).collect()
    }

    pub fn normals(&mut self, n: usize) -> Vec<f64> {
        (0..n).map(|_| self.normal()).collect()
    }

    pub fn exponentials(&mut self, n: usize) -> Vec<f64> {
        (0..n).map(|_| self.exponential()).collect()
    }

    pub fn betas(&mut self, a: f64, b: f64, n: usize) -> Vec<f64> {
        (0..n).map(|_| self.beta(a, b)).collect()
    }
}

// Sum small factorials directly and use Stirling's series above 15.
fn log_factorial(n: f64) -> f64 {
    if n < 16. {
        return ((2..=n as u64).product::<u64>() as f64).ln();
    }
    let t = 1. / (n * n);
    let correction = (1. / 12. - t * (1. / 360. - t * (1. / 1260. - t / 1680.))) / n;
    (n + 0.5) * n.ln() - n + 0.5 * std::f64::consts::TAU.ln() + correction
}

#[cfg(test)]
mod tests;
