//! R3.5: the statistics MROS computes itself, from a sweep's signed results, as the design you
//! approved registered them (`docs/R3-PLAN.md`, Amendment 1 § C). MROS vouches for their
//! arithmetic, never for the code that produced the values (the code review's) nor for the
//! assumptions (the design's).
//!
//! - **Paired** (`paired_t`): arms run on the same seeds share each seed's environment draws, so
//!   they are compared seed by seed, on the differences. Valid whatever the correlation.
//! - **Welch** (`welch_t`): arms on disjoint seeds, with the Welch–Satterthwaite degrees of freedom.
//!   Never for seed-matched arms: their values aren't independent.
//! - **Holm** (`holm`): the step-down correction over a family of tests.
//! - **Equivalence** (`tost_paired`): two one-sided paired tests against a registered margin.
//! - **Bootstrap** (`bootstrap_mean`): a percentile interval of a mean difference, resampling whole
//!   seeds, from a recorded seed, so anyone can draw it again.
//! - **The intermediate optimum** (`interior_optimum`): an intersection–union test.
//!
//! The t distribution is exact: Student's, through the regularized incomplete beta function.
//!
//! `results` computes with it, for R3.7's results stage; until then only tests call it.
#![allow(dead_code)]
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Alternative {
    /// The first's mean is less than the second's (or the difference is below zero).
    Less,
    Greater,
    TwoSided,
}

impl Alternative {
    pub fn parse(s: &str) -> Option<Alternative> {
        match s {
            "less" => Some(Alternative::Less),
            "greater" => Some(Alternative::Greater),
            "two-sided" => Some(Alternative::TwoSided),
            _ => None,
        }
    }
    fn opposite(self) -> Alternative {
        match self {
            Alternative::Less => Alternative::Greater,
            Alternative::Greater => Alternative::Less,
            Alternative::TwoSided => Alternative::TwoSided,
        }
    }
}

pub fn mean(x: &[f64]) -> f64 {
    x.iter().sum::<f64>() / x.len() as f64
}

/// The sample variance, with n − 1.
pub fn variance(x: &[f64]) -> f64 {
    let m = mean(x);
    x.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / (x.len() as f64 - 1.0)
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

/// The continued fraction of the incomplete beta function (Numerical Recipes' `betacf`, by the
/// modified Lentz method).
fn betacf(a: f64, b: f64, x: f64) -> f64 {
    const MAXIT: usize = 500;
    const EPS: f64 = 3e-16;
    const FPMIN: f64 = 1e-300;
    let (qab, qap, qam) = (a + b, a + 1.0, a - 1.0);
    let mut c = 1.0;
    let mut d = 1.0 - qab * x / qap;
    if d.abs() < FPMIN {
        d = FPMIN;
    }
    d = 1.0 / d;
    let mut h = d;
    for m in 1..=MAXIT {
        let m = m as f64;
        let m2 = 2.0 * m;
        let aa = m * (b - m) * x / ((qam + m2) * (a + m2));
        d = 1.0 + aa * d;
        if d.abs() < FPMIN {
            d = FPMIN;
        }
        c = 1.0 + aa / c;
        if c.abs() < FPMIN {
            c = FPMIN;
        }
        d = 1.0 / d;
        h *= d * c;
        let aa = -(a + m) * (qab + m) * x / ((a + m2) * (qap + m2));
        d = 1.0 + aa * d;
        if d.abs() < FPMIN {
            d = FPMIN;
        }
        c = 1.0 + aa / c;
        if c.abs() < FPMIN {
            c = FPMIN;
        }
        d = 1.0 / d;
        let del = d * c;
        h *= del;
        if (del - 1.0).abs() < EPS {
            break;
        }
    }
    h
}

/// The regularized incomplete beta function I_x(a, b).
pub fn betai(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let bt = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
    if x < (a + 1.0) / (a + b + 2.0) {
        bt * betacf(a, b, x) / a
    } else {
        1.0 - bt * betacf(b, a, 1.0 - x) / b
    }
}

/// Student's t distribution's upper tail, P(T > t), with `df` degrees of freedom.
pub fn t_sf(t: f64, df: f64) -> f64 {
    if t.is_infinite() {
        return if t > 0.0 { 0.0 } else { 1.0 };
    }
    let tail = 0.5 * betai(df / 2.0, 0.5, df / (df + t * t));
    if t >= 0.0 {
        tail
    } else {
        1.0 - tail
    }
}

/// A statistic's p-value under its alternative.
pub fn p_value(t: f64, df: f64, alternative: Alternative) -> f64 {
    match alternative {
        Alternative::Greater => t_sf(t, df),
        Alternative::Less => t_sf(-t, df),
        Alternative::TwoSided => (2.0 * t_sf(t.abs(), df)).min(1.0),
    }
}

/// One test's result: the estimate (a mean difference, the first's less the second's), its
/// standard error, the statistic, its degrees of freedom and its p-value.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Test {
    pub test: &'static str,
    pub n: usize,
    pub n2: Option<usize>,
    pub estimate: f64,
    pub se: f64,
    pub t: f64,
    pub df: f64,
    pub p: f64,
    pub alternative: Alternative,
}

/// The statistic when its standard error is zero: no difference at all, or one with no spread.
fn degenerate(estimate: f64) -> f64 {
    if estimate == 0.0 {
        0.0
    } else if estimate > 0.0 {
        f64::INFINITY
    } else {
        f64::NEG_INFINITY
    }
}

/// The paired t test of `x` against `y`, seed by seed (`x[i]` and `y[i]` the same seed): on the
/// differences `x − y`, with n − 1 degrees of freedom. None with fewer than two pairs.
pub fn paired_t(x: &[f64], y: &[f64], alternative: Alternative) -> Option<Test> {
    if x.len() != y.len() || x.len() < 2 {
        return None;
    }
    let d: Vec<f64> = x.iter().zip(y).map(|(a, b)| a - b).collect();
    let (n, estimate) = (d.len(), mean(&d));
    let se = (variance(&d) / n as f64).sqrt();
    let df = n as f64 - 1.0;
    let t = if se > 0.0 { estimate / se } else { degenerate(estimate) };
    Some(Test { test: "paired-t", n, n2: None, estimate, se, t, df, p: p_value(t, df, alternative), alternative })
}

/// Welch's t test of `x` against `y`, arms on disjoint seeds: the Welch–Satterthwaite degrees of
/// freedom. None with fewer than two values in either.
pub fn welch_t(x: &[f64], y: &[f64], alternative: Alternative) -> Option<Test> {
    if x.len() < 2 || y.len() < 2 {
        return None;
    }
    let (nx, ny) = (x.len() as f64, y.len() as f64);
    let (vx, vy) = (variance(x) / nx, variance(y) / ny);
    let estimate = mean(x) - mean(y);
    let se = (vx + vy).sqrt();
    let df = if vx + vy > 0.0 { (vx + vy).powi(2) / (vx * vx / (nx - 1.0) + vy * vy / (ny - 1.0)) } else { nx + ny - 2.0 };
    let t = if se > 0.0 { estimate / se } else { degenerate(estimate) };
    Some(Test { test: "welch-t", n: x.len(), n2: Some(y.len()), estimate, se, t, df, p: p_value(t, df, alternative), alternative })
}

/// Holm's step-down adjusted p-values, in the order given: the i-th smallest p times (m − i + 1),
/// made non-decreasing in that order, at most 1. A test of the family rejects at α when its
/// adjusted p is at most α.
pub fn holm(ps: &[f64]) -> Vec<f64> {
    let m = ps.len();
    let mut order: Vec<usize> = (0..m).collect();
    order.sort_by(|a, b| ps[*a].partial_cmp(&ps[*b]).unwrap_or(std::cmp::Ordering::Equal));
    let mut adjusted = vec![0.0; m];
    let mut running: f64 = 0.0;
    for (rank, &i) in order.iter().enumerate() {
        running = running.max(((m - rank) as f64 * ps[i]).min(1.0));
        adjusted[i] = running;
    }
    adjusted
}

/// Two one-sided paired tests of equivalence: the mean difference `x − y` lies within
/// (−margin, margin) when both reject at α, the difference above −margin and below margin. Its p
/// is the larger of the two.
pub fn tost_paired(x: &[f64], y: &[f64], margin: f64) -> Option<Value> {
    let lower_shifted: Vec<f64> = x.iter().map(|v| v + margin).collect();
    let upper_shifted: Vec<f64> = x.iter().map(|v| v - margin).collect();
    let lower = paired_t(&lower_shifted, y, Alternative::Greater)?;
    let upper = paired_t(&upper_shifted, y, Alternative::Less)?;
    let p = lower.p.max(upper.p);
    Some(json!({ "test": "tost-paired", "margin": margin, "estimate": lower.estimate - margin, "lower": lower, "upper": upper, "p": p }))
}

/// SplitMix64, from its seed: a bootstrap drawn again from the same seed is the same.
struct SplitMix(u64);

impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// A quantile of sorted values, linearly between ranks (R's type 7).
fn quantile(sorted: &[f64], q: f64) -> f64 {
    let h = (sorted.len() as f64 - 1.0) * q;
    let (lo, hi) = (h.floor() as usize, h.ceil() as usize);
    sorted[lo] + (h - lo as f64) * (sorted[hi] - sorted[lo])
}

/// A percentile interval of the mean of `d` at `level`, from `reps` resamples of whole seeds (each
/// a seed's difference, drawn with replacement), drawn from `seed`. None for no values.
pub fn bootstrap_mean(d: &[f64], reps: usize, seed: u64, level: f64) -> Option<(f64, f64)> {
    if d.is_empty() || reps == 0 {
        return None;
    }
    let mut rng = SplitMix(seed);
    let mut means: Vec<f64> = (0..reps).map(|_| (0..d.len()).map(|_| d[rng.below(d.len())]).sum::<f64>() / d.len() as f64).collect();
    means.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let tail = (1.0 - level) / 2.0;
    Some((quantile(&means, tail), quantile(&means, 1.0 - tail)))
}

/// The intermediate optimum, an intersection–union test (your correction 3). K*, chosen on the
/// pilot's own seeds, is compared seed by seed with the smallest memory's arm and with the
/// largest's, each by a one-sided paired test at α in the registered direction (`lower_is_better`:
/// fewer steps is better).
/// - **Supported** only when both reject. The test holds α by construction, with no correction.
/// - **Refuted** when an end arm is better than K*: either end's own one-sided paired test at α/2
///   (Bonferroni over the two ends). The optimum is then at an end.
/// - **Inconclusive** otherwise.
pub fn interior_optimum(optimum: &[f64], smallest: &[f64], largest: &[f64], alpha: f64, lower_is_better: bool) -> Option<Value> {
    let better = if lower_is_better { Alternative::Less } else { Alternative::Greater };
    let vs_smallest = paired_t(optimum, smallest, better)?;
    let vs_largest = paired_t(optimum, largest, better)?;
    let smallest_better = paired_t(optimum, smallest, better.opposite())?;
    let largest_better = paired_t(optimum, largest, better.opposite())?;
    let supported = vs_smallest.p < alpha && vs_largest.p < alpha;
    let refuted = !supported && (smallest_better.p < alpha / 2.0 || largest_better.p < alpha / 2.0);
    let status = if supported {
        "supported"
    } else if refuted {
        "refuted"
    } else {
        "inconclusive"
    };
    Some(json!({
        "test": "iut-interior-optimum", "alpha": alpha, "lowerIsBetter": lower_is_better, "status": status,
        "optimumBetterThanSmallest": vs_smallest, "optimumBetterThanLargest": vs_largest,
        "smallestBetter": smallest_better, "largestBetter": largest_better,
        "rule": "supported when K* is better than both ends, each one-sided at α (an intersection–union test, no correction); refuted when either end is better than K* at α/2 (Bonferroni over the two); inconclusive otherwise",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    /// The t distribution against published values and closed forms: P(T > 2.228, 10) = 0.025 and
    /// P(T > 1.812, 10) = 0.05 (the tables' critical values), P(T > 2.0, 10) = 0.036694, P(T > 1.0,
    /// 1) = 0.25 (Cauchy), and with 4 degrees of freedom the closed form P(T > t) = 1/2 −
    /// t(t² + 6) / (2(t² + 4)^1.5): P(T > 3.0, 4) = 0.019970984 (checked apart by integrating the
    /// density, 2026-11-06).
    #[test]
    fn the_t_distribution_matches_its_tables() {
        assert!(close(t_sf(2.228_138_85, 10.0), 0.025, 1e-7), "{}", t_sf(2.228_138_85, 10.0));
        assert!(close(t_sf(1.812_461_12, 10.0), 0.05, 1e-7));
        assert!(close(t_sf(2.0, 10.0), 0.036_694_017, 1e-8), "{}", t_sf(2.0, 10.0));
        let four = |t: f64| 0.5 - t * (t * t + 6.0) / (2.0 * (t * t + 4.0).powf(1.5));
        assert!(close(t_sf(3.0, 4.0), 0.019_970_984, 1e-8) && close(t_sf(3.0, 4.0), four(3.0), 1e-12), "{}", t_sf(3.0, 4.0));
        assert!(close(t_sf(0.5, 4.0), four(0.5), 1e-12) && close(t_sf(7.0, 4.0), four(7.0), 1e-12));
        assert!(close(t_sf(1.0, 1.0), 0.25, 1e-12));
        assert!(close(t_sf(-2.0, 10.0), 1.0 - 0.036_694_017, 1e-8));
        assert!(close(p_value(2.0, 10.0, Alternative::TwoSided), 0.073_388_034, 1e-8));
    }

    /// Paired, by hand: differences 1, 2, 3, 4, 5 (mean 3, sd √2.5, se √0.5), t = 3/√0.5 =
    /// 4.242641, 4 df, one-sided p = 0.0066178 (4 df's closed form).
    #[test]
    fn the_paired_test_matches_a_hand_computation() {
        let x = [11.0, 12.0, 13.0, 14.0, 15.0];
        let y = [10.0, 10.0, 10.0, 10.0, 10.0];
        let t = paired_t(&x, &y, Alternative::Greater).unwrap();
        assert!(close(t.estimate, 3.0, 1e-12) && close(t.se, 0.5f64.sqrt(), 1e-12) && close(t.t, 4.242_640_687, 1e-8) && t.df == 4.0, "{t:?}");
        assert!(close(t.p, 0.006_617_80, 1e-8), "{}", t.p);
        assert!(close(paired_t(&x, &y, Alternative::Less).unwrap().p, 1.0 - 0.006_617_80, 1e-8));
        assert!(paired_t(&x[..1], &y[..1], Alternative::Less).is_none() && paired_t(&x, &y[..4], Alternative::Less).is_none());
        // No spread: an exact difference is certain; none at all is none.
        assert_eq!(paired_t(&[2.0, 2.0], &[1.0, 1.0], Alternative::Greater).unwrap().p, 0.0);
        assert_eq!(paired_t(&[1.0, 1.0], &[1.0, 1.0], Alternative::TwoSided).unwrap().p, 1.0);
    }

    /// Welch, by hand: x = 1..5 (mean 3, var 2.5), y = 2, 4, 6, 8, 10 (mean 6, var 10). se =
    /// √(0.5 + 2) = 1.581139, t = −1.897367, df = 2.5² / (0.25/4 + 4/4) = 5.882353; two-sided p =
    /// 0.1075312 (checked apart by integrating the density at that df, 2026-11-06).
    #[test]
    fn the_welch_test_matches_a_hand_computation() {
        let t = welch_t(&[1.0, 2.0, 3.0, 4.0, 5.0], &[2.0, 4.0, 6.0, 8.0, 10.0], Alternative::TwoSided).unwrap();
        assert!(close(t.t, -1.897_366_596, 1e-8) && close(t.df, 5.882_352_941, 1e-8), "{t:?}");
        assert!(close(t.p, 0.107_531_19, 1e-7), "{}", t.p);
    }

    /// Holm, by hand: p = 0.01, 0.04, 0.03, 0.005 → sorted 0.005, 0.01, 0.03, 0.04 times 4, 3, 2,
    /// 1 = 0.02, 0.03, 0.06, 0.04, made non-decreasing: 0.02, 0.03, 0.06, 0.06.
    #[test]
    fn holms_correction_matches_a_hand_computation() {
        let a = holm(&[0.01, 0.04, 0.03, 0.005]);
        let want = [0.03, 0.06, 0.06, 0.02];
        assert!(a.iter().zip(want).all(|(x, y)| close(*x, y, 1e-12)), "{a:?}");
        assert_eq!(holm(&[0.6, 0.9]), vec![1.0, 1.0], "capped at 1");
    }

    /// Two one-sided tests: differences 0.1 ± small, margin 1: both reject, equivalent; margin 0.05:
    /// the upper test can't reject.
    #[test]
    fn the_two_one_sided_tests_bound_a_difference_by_its_margin() {
        let x = [10.1, 10.3, 9.9, 10.2, 10.0, 10.1];
        let y = [10.0; 6];
        let wide = tost_paired(&x, &y, 1.0).unwrap();
        assert!(wide["p"].as_f64().unwrap() < 0.001, "{wide}");
        let narrow = tost_paired(&x, &y, 0.05).unwrap();
        assert!(narrow["p"].as_f64().unwrap() > 0.5, "{narrow}");
    }

    /// The bootstrap: the same seed draws the same interval; no spread, no width; an interval
    /// around a clear difference holds its mean and not zero.
    #[test]
    fn a_bootstrap_resamples_whole_seeds_and_draws_again_from_its_seed() {
        let d = [3.0, 4.0, 5.0, 2.0, 6.0, 4.0, 3.0, 5.0];
        let a = bootstrap_mean(&d, 2_000, 42, 0.95).unwrap();
        assert_eq!(a, bootstrap_mean(&d, 2_000, 42, 0.95).unwrap(), "its seed draws it again");
        // Another seed draws other resamples (a few, so their endpoints differ).
        assert!((43..60).any(|s| bootstrap_mean(&d, 5, s, 0.5).unwrap() != bootstrap_mean(&d, 5, 42, 0.5).unwrap()));
        assert!(a.0 < mean(&d) && mean(&d) < a.1 && a.0 > 0.0, "{a:?}");
        assert_eq!(bootstrap_mean(&[2.0; 5], 100, 1, 0.95).unwrap(), (2.0, 2.0));
        assert!(bootstrap_mean(&[], 100, 1, 0.95).is_none());
    }

    /// The intermediate optimum: supported when K* beats both ends; refuted when the smallest beats
    /// K*, as the Critic's numbers suggest; inconclusive when K* beats only one end.
    #[test]
    fn the_intermediate_optimum_is_supported_refuted_or_inconclusive_by_its_registered_rule() {
        // Each arm's own noise (a seed's shared draw, and its own), so paired differences vary.
        let seeds = 12;
        let shared = |i: usize| (i % 3) as f64;
        let own = |i: usize, k: usize| (((i * 7 + k * 3) % 5) as f64 - 2.0) * 1.5;
        let arm = |level: f64, k: usize| -> Vec<f64> { (0..seeds).map(|i| level + shared(i) + own(i, k)).collect() };
        let status = |o: &[f64], s: &[f64], l: &[f64]| interior_optimum(o, s, l, 0.05, true).unwrap()["status"].as_str().unwrap().to_string();
        assert_eq!(status(&arm(60.0, 0), &arm(90.0, 1), &arm(80.0, 2)), "supported");
        assert_eq!(status(&arm(70.0, 0), &arm(45.0, 1), &arm(80.0, 2)), "refuted", "the fewest steps at the smallest memory");
        assert_eq!(status(&arm(60.0, 0), &arm(90.0, 1), &arm(60.3, 2)), "inconclusive", "better than one end only");
        let r = interior_optimum(&arm(60.0, 0), &arm(90.0, 1), &arm(80.0, 2), 0.05, true).unwrap();
        assert!(r["rule"].as_str().unwrap().contains("no correction") && r["optimumBetterThanSmallest"]["p"].as_f64().unwrap() < 0.05, "{r}");
        // At the refutation's boundary: the smallest end better than K* at one-sided p ≈ 0.042,
        // under α but not α/2, refutes nothing (Bonferroni over the two ends): inconclusive.
        let e: Vec<f64> = (0..12).map(|i| if i % 2 == 0 { 1.0 } else { -1.0 }).collect();
        let optimum: Vec<f64> = (0..12).map(|i| 50.0 + (i % 4) as f64).collect();
        let smallest: Vec<f64> = optimum.iter().zip(&e).map(|(o, e)| o - (1.0 + 1.745 * e)).collect();
        let largest: Vec<f64> = optimum.iter().map(|o| o + 30.0).collect::<Vec<_>>().iter().zip(&e).map(|(l, e)| l + e).collect();
        let r = interior_optimum(&optimum, &smallest, &largest, 0.05, true).unwrap();
        let p = r["smallestBetter"]["p"].as_f64().unwrap();
        assert!(p > 0.025 && p < 0.05 && r["status"] == "inconclusive", "{p}: {r}");
    }
}
