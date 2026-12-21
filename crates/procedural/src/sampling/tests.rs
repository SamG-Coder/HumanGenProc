//! Synthetic reference draws from numpy.random.default_rng (NumPy 2.5.3).
use super::Rng;

#[test]
fn seed_sequence_and_full_width_advance() {
    for (seed, first) in [
        (0, 11_749_869_230_777_074_271),
        (511, 17_457_241_490_941_774_128),
        (1001, 11_300_381_868_182_268_472),
        (u64::MAX, 12_544_278_110_101_001_871),
    ] {
        assert_eq!(Rng::seed(seed).word(), first);
    }
    let mut rng = Rng::new();
    rng.advance(u64::MAX);
    assert_eq!(rng.word(), 11_295_700_362_189_341_597);
}

#[test]
fn bounded_draws_preserve_the_unused_high_word() {
    let mut rng = Rng::seed(1001);
    assert_eq!(rng.choice(4), 3);
    assert_eq!(rng.random(), 0.015_700_467_820_331_52);
    assert_eq!(rng.choice(4), 2);
    assert_eq!(rng.choice(1), 0);
    assert_eq!(rng.choice(7), 3);
    assert_eq!(rng.random(), 0.857_890_064_541_124_9);
    assert_eq!(Rng::new().permutation(9), [6, 1, 8, 2, 5, 3, 7, 4, 0]);
}

#[test]
fn central_and_tail_draws_match_at_strand_precision() {
    // The analytic recurrence can differ from precomputed double tables by
    // a few final bits. Check both the tail and the draw immediately after it.
    let normal = Rng::new().normals(1848);
    let exponential = Rng::new().exponentials(837);
    for (value, expected) in [
        (normal[0], -0.554_000_867_442_05),
        (normal[1846], 3.714_234_764_462_576_6),
        (normal[1847], -0.974_857_330_103_466),
        (exponential[0], 0.629_599_499_210_339_1),
        (exponential[835], 9.697_175_511_228_622),
        (exponential[836], 0.078_690_049_788_654_86),
        (Rng::new().beta(1.4, 1.55), 0.296_048_711_398_476_4),
        (Rng::new().beta(1.7, 1.7), 0.342_651_909_742_949_96),
    ] {
        assert!((value - expected).abs() < 1e-13);
        assert_eq!(value as f32, expected as f32);
    }
}

#[test]
fn poisson_handles_zero_density_and_both_sides_of_the_cutoff() {
    let mut rng = Rng::new();
    let counts = [0., 0.5, 3., 10., 22., 73., 106., 1.1].map(|rate| rng.poisson(rate));
    assert_eq!(counts, [0, 1, 4, 10, 27, 64, 111, 1]);
}

#[test]
fn body_offset_matches_two_complete_sides() {
    let mut rng = Rng::new();
    for _ in 0..2 {
        for n in [117, 180] {
            rng.randoms(2 * n);
            rng.normals(5 * n);
            rng.permutation(n);
            rng.randoms(n);
        }
        rng.betas(1.4, 1.55, 600);
        rng.betas(1.7, 1.7, 600);
        rng.normals(8 * 600);
        rng.randoms(2 * 600);
    }
    let body = Rng::body();
    assert_eq!(rng.state, body.state);
    assert_eq!(rng.spare, body.spare);
    assert_eq!(rng.random(), 0.261_919_441_913_823_44);
}
