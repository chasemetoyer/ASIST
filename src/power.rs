//! R2.7: a design's statistical power, computed by MROS from the numbers the design states. MROS
//! vouches for the arithmetic, never the assumptions: those are the design's, grounded by its
//! claims.
//!
//! **The formula,** for a two-sample comparison of a treatment arm with its baseline, `n`
//! independent runs per arm (one per seed): the exact noncentral t. With `d = effect ÷ √variance`
//! (the effect a difference in the metric's mean, the variance σ² of one run's value), the test's
//! statistic follows a noncentral t with `2n − 2` degrees of freedom and noncentrality `d·√(n/2)`,
//! and its power is the chance it passes the test's critical value: `P(|T′| > t(1 − α/2, 2n − 2))`
//! two-sided, `P(T′ > t(1 − α, 2n − 2))` one-sided. Computed by integrating over the chi-square
//! distribution, so it matches G*Power's figures (d = 0.5, n = 64, α = 0.05 two-sided: 0.8015).
//! The z approximation overstates power at small `n`, where five seeds decide the label: it is
//! used only for a z test.
//!
//! **The tests it computes power for:** Welch's and Student's t (the same, for equal arms and
//! variances), and the z test. Any other test gets no figure, and its design is exploratory.

/// The tests MROS computes power for.
pub const TESTS: &[&str] = &["welch-t", "student-t", "t", "two-sample-t", "z"];

/// The standard normal's distribution function.
pub fn norm_cdf(x: f64) -> f64 {
    0.5 * erfc(-x / std::f64::consts::SQRT_2)
}

/// The complementary error function (W. J. Cody's rational approximations, as Numerical Recipes'
/// `erfcc`, accurate to about 1.2e-7).
fn erfc(x: f64) -> f64 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.5 * z);
    let r = t * (-z * z - 1.265_512_23 + t * (1.000_023_68 + t * (0.374_091_96 + t * (0.096_784_18 + t * (-0.186_288_06 + t * (0.278_868_07 + t * (-1.135_203_98 + t * (1.488_515_87 + t * (-0.822_152_23 + t * 0.170_872_77))))))))).exp();
    if x >= 0.0 { r } else { 2.0 - r }
}

/// ln Γ(x), for x > 0 (Lanczos, g = 7).
fn ln_gamma(x: f64) -> f64 {
    const G: [f64; 9] = [0.999_999_999_999_809_9, 676.520_368_121_885_1, -1_259.139_216_722_402_8, 771.323_428_777_653_1, -176.615_029_162_140_6, 12.507_343_278_686_905, -0.138_571_095_265_720_12, 9.984_369_578_019_572e-6, 1.505_632_735_149_311_6e-7];
    if x < 0.5 {
        return (std::f64::consts::PI / (std::f64::consts::PI * x).sin()).ln() - ln_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let mut a = G[0];
    let t = x + 7.5;
    for (i, g) in G.iter().enumerate().skip(1) {
        a += g / (x + i as f64);
    }
    0.5 * (2.0 * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

/// The chi-square density with `df` degrees of freedom (df ≥ 2).
fn chi2_pdf(v: f64, df: f64) -> f64 {
    if v <= 0.0 {
        return if (df - 2.0).abs() < 1e-12 { 0.5 } else { 0.0 };
    }
    ((df / 2.0 - 1.0) * v.ln() - v / 2.0 - (df / 2.0) * std::f64::consts::LN_2 - ln_gamma(df / 2.0)).exp()
}

/// P(T′ > c) for a noncentral t with `df` degrees of freedom and noncentrality `ncp`:
/// ∫ (1 − Φ(c·√(v/df) − ncp)) χ²_df(v) dv, by Simpson's rule.
fn noncentral_t_sf(c: f64, df: f64, ncp: f64) -> f64 {
    const N: usize = 4000;
    let hi = df + 40.0 * (2.0 * df).sqrt() + 40.0;
    let h = hi / N as f64;
    let mut total = 0.0;
    for i in 0..=N {
        let v = i as f64 * h;
        let w = if i == 0 || i == N { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 };
        total += w * (1.0 - norm_cdf(c * (v / df).sqrt() - ncp)) * chi2_pdf(v, df);
    }
    (total * h / 3.0).clamp(0.0, 1.0)
}

/// The t distribution's critical value with `upper` of its probability above it.
fn t_critical(upper: f64, df: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, 60.0);
    for _ in 0..80 {
        let mid = (lo + hi) / 2.0;
        if noncentral_t_sf(mid, df, 0.0) > upper {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}

/// The standard normal's critical value with `upper` of its probability above it.
fn z_critical(upper: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, 40.0);
    for _ in 0..100 {
        let mid = (lo + hi) / 2.0;
        if 1.0 - norm_cdf(mid) > upper {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}

/// A design's power, as MROS computed it.
#[derive(Debug, Clone, PartialEq)]
pub struct Power {
    pub value: f64,
    pub d: f64,
    pub df: f64,
    pub critical: f64,
}

/// The power of a two-sample test (`test`, one of `TESTS`) of an effect `effect` in a metric whose
/// one run's variance is `variance`, with `n` runs per arm, at level `alpha`, two- or one-sided.
/// Refused: variance 0 or less, α outside (0, 0.5), fewer than 2 runs per arm, a test not in
/// `TESTS`.
pub fn two_sample(test: &str, effect: f64, variance: f64, n: u64, alpha: f64, two_sided: bool) -> Result<Power, String> {
    if !TESTS.contains(&test) {
        return Err(format!("MROS computes power for {} only", TESTS.join(", ")));
    }
    if !(variance.is_finite() && variance > 0.0) {
        return Err("its variance must be a number above 0".into());
    }
    if !(alpha.is_finite() && alpha > 0.0 && alpha < 0.5) {
        return Err("its alpha must be between 0 and 0.5".into());
    }
    if n < 2 {
        return Err("a two-sample test needs at least 2 runs per arm".into());
    }
    if !effect.is_finite() {
        return Err("its effect size must be a number".into());
    }
    let d = effect.abs() / variance.sqrt();
    let n_f = n as f64;
    let shift = d * (n_f / 2.0).sqrt();
    let tail = if two_sided { alpha / 2.0 } else { alpha };
    if test == "z" {
        let critical = z_critical(tail);
        let value = (1.0 - norm_cdf(critical - shift)) + if two_sided { norm_cdf(-critical - shift) } else { 0.0 };
        return Ok(Power { value: value.clamp(0.0, 1.0), d, df: f64::INFINITY, critical });
    }
    let df = 2.0 * n_f - 2.0;
    let critical = t_critical(tail, df);
    let value = noncentral_t_sf(critical, df, shift) + if two_sided { noncentral_t_sf(critical, df, -shift) } else { 0.0 };
    Ok(Power { value: value.clamp(0.0, 1.0), d, df, critical })
}

/// What a design's power makes it: confirmatory at 0.8 or above, else exploratory.
pub fn label(power: Option<f64>) -> &'static str {
    match power {
        Some(p) if p >= 0.8 => "confirmatory",
        _ => "exploratory",
    }
}

/// The formula, in words, as a design's record and the card state it.
pub const FORMULA: &str = "the exact noncentral t: P(|T′| > t(1 − α/2, 2n − 2)) two-sided (P(T′ > t(1 − α, 2n − 2)) one-sided), T′ with 2n − 2 degrees of freedom and noncentrality d·√(n/2), d = the effect ÷ √variance, n = its seeds, independent runs per arm; a z test by the normal distribution";

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn its_power_matches_g_powers_and_never_the_z_approximations_at_small_n() {
        // G*Power's textbook figures: d = 0.5 with 64 runs per arm, and d = 1 with 17.
        let p = two_sample("welch-t", 0.5, 1.0, 64, 0.05, true).unwrap();
        assert!(close(p.value, 0.8015, 0.0005) && close(p.critical, 1.979, 0.001) && p.df == 126.0, "{p:?}");
        assert!(close(two_sample("student-t", 1.0, 1.0, 17, 0.05, true).unwrap().value, 0.8070, 0.0005));
        // An effect of 0.4 in a metric whose variance is 0.04: d = 2, at five seeds. The z
        // approximation would say 0.885, confirmatory; the noncentral t says 0.79, exploratory.
        let small = two_sample("welch-t", 0.4, 0.04, 5, 0.05, true).unwrap();
        assert!(close(small.d, 2.0, 1e-9) && close(small.value, 0.7905, 0.001) && label(Some(small.value)) == "exploratory", "{small:?}");
        let z = two_sample("z", 0.4, 0.04, 5, 0.05, true).unwrap();
        assert!(close(z.value, 0.8854, 0.001) && label(Some(z.value)) == "confirmatory", "{z:?}");
        // One-sided: G*Power's 0.8787.
        assert!(close(two_sample("welch-t", 0.5, 1.0, 64, 0.05, false).unwrap().value, 0.8787, 0.0005));
        // No effect: power is alpha.
        assert!(close(two_sample("welch-t", 0.0, 1.0, 10, 0.05, true).unwrap().value, 0.05, 0.002));
    }

    #[test]
    fn what_it_cant_compute_is_said_never_guessed() {
        assert!(two_sample("mann-whitney", 0.5, 1.0, 10, 0.05, true).unwrap_err().contains("MROS computes power for"));
        assert!(two_sample("welch-t", 0.5, 0.0, 10, 0.05, true).unwrap_err().contains("variance"));
        assert!(two_sample("welch-t", 0.5, 1.0, 10, 0.5, true).unwrap_err().contains("alpha"));
        assert!(two_sample("welch-t", 0.5, 1.0, 1, 0.05, true).unwrap_err().contains("at least 2 runs"));
        assert_eq!(label(None), "exploratory");
        assert_eq!(label(Some(0.8)), "confirmatory");
    }
}
