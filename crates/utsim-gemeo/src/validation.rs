//! Real against simulated, for one KPI: is the model a fair picture of the plant?
//!
//! The real side is one series of windows; the simulated side is the same KPI in the
//! windows of `R` replications of the model ([`crate::simdist::simulate_windows`]).
//! [`compare`] answers three questions.
//!
//! **Do the means differ?** Consecutive windows of a system with queues are not
//! independent, so the standard error of the real mean uses an effective sample size from
//! the lag-1 autocorrelation `r` of the windows (an AR(1) approximation):
//! `n_ef = n·(1 − r)/(1 + r)` when `r > 0`, at least 2. The simulated mean is the mean of
//! the replication means, which are independent: its standard error is their standard
//! deviation over `√R`. The difference real − simulated has the standard error
//! `√(se_real² + se_sim²)` and Welch-Satterthwaite degrees of freedom (from `n_ef − 1`
//! and `R − 1`), which give the confidence interval and the two-sided p-value. With a
//! single replication, the simulated windows are treated like the real ones.
//!
//! **Do the distributions differ?** The two-sample Kolmogorov-Smirnov test between the
//! real windows and every simulated window, with the effective sample sizes of both sides
//! in the p-value (the simulated one from the average lag-1 autocorrelation inside the
//! replications). It looks at location, spread and shape together.
//!
//! **How precise is all this?** The half-width of the interval of each mean, the relative
//! error of the model `(simulated − real)/|real|` with an interval by the delta method,
//! and the number of real windows a wanted relative half-width would take
//! (`n·(half-width/(target·|mean|))²`).
//!
//! Several KPIs are tested at once: [`benjamini_hochberg`] keeps the false discovery rate.
//! Few windows give little power: "no difference found" does not prove the model right.

use serde::Serialize;
use utsim_stats::nonparametric::{ks_two_sample, ks_two_sample_p};
use utsim_stats::special::{t_cdf, t_ppf};

/// Mean, spread and precision of one side.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Side {
    /// Windows.
    pub n: usize,
    pub mean: f64,
    /// Standard deviation of the windows.
    pub sd: f64,
    /// Lag-1 autocorrelation of the windows (within the replications, on the simulated
    /// side); 0 with fewer than 3 windows or no spread.
    pub r1: f64,
    /// Effective number of independent windows.
    pub n_eff: f64,
    /// Standard error of the mean.
    pub se: f64,
    /// Degrees of freedom behind `se`.
    pub df: f64,
    /// Half-width of the confidence interval of the mean.
    pub half_width: f64,
}

impl Side {
    /// Half-width over the absolute mean (`None` for a zero mean).
    pub fn relative_half_width(&self) -> Option<f64> {
        (self.mean != 0.0 && self.half_width.is_finite()).then(|| self.half_width / self.mean.abs())
    }
}

/// Real against simulated for one KPI.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Comparison {
    pub level: f64,
    pub real: Side,
    pub simulated: Side,
    /// Replications behind the simulated side.
    pub replications: usize,
    /// Real mean − simulated mean.
    pub difference: f64,
    pub se: f64,
    pub df: f64,
    pub t: f64,
    /// Two-sided p-value of "the means are equal".
    pub p_value: f64,
    /// Confidence interval of the difference.
    pub ci: (f64, f64),
    /// Largest gap between the two empirical distributions (Kolmogorov-Smirnov).
    pub ks_d: f64,
    /// Where the gap is largest.
    pub ks_at: f64,
    /// p-value of "the distributions are equal", with the effective sample sizes.
    pub ks_p: f64,
    /// `(simulated − real)/|real|`; `None` when the real mean is zero.
    pub relative_error: Option<f64>,
    /// Interval of the relative error (delta method).
    pub relative_error_ci: Option<(f64, f64)>,
}

impl Comparison {
    /// Real windows needed for the real mean to have the relative half-width `target`
    /// (0.05 for 5 %), keeping the spread and the autocorrelation seen. `None` when the
    /// real mean is zero or the target is not positive.
    pub fn windows_for(&self, target: f64) -> Option<usize> {
        let now = self.real.relative_half_width()?;
        if target.is_nan() || target <= 0.0 || !now.is_finite() {
            return None;
        }
        let n = self.real.n as f64 * (now / target).powi(2);
        Some((n.ceil() as usize).max(2))
    }
}

fn mean(xs: &[f64]) -> f64 {
    xs.iter().sum::<f64>() / xs.len() as f64
}

/// Sample standard deviation (0 with fewer than two values).
fn sd(xs: &[f64]) -> f64 {
    if xs.len() < 2 {
        return 0.0;
    }
    let m = mean(xs);
    (xs.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (xs.len() - 1) as f64).sqrt()
}

/// Sums of the lag-1 cross products and of the squares around the mean of a series.
fn lag1_sums(xs: &[f64]) -> (f64, f64) {
    if xs.len() < 3 {
        return (0.0, 0.0);
    }
    let m = mean(xs);
    let num: f64 = xs.windows(2).map(|w| (w[0] - m) * (w[1] - m)).sum();
    let den: f64 = xs.iter().map(|x| (x - m).powi(2)).sum();
    (num, den)
}

/// Lag-1 autocorrelation of a series (0 with fewer than 3 values or no spread).
pub fn lag1(xs: &[f64]) -> f64 {
    let (num, den) = lag1_sums(xs);
    if den > 0.0 { num / den } else { 0.0 }
}

/// Effective number of independent values of `n` values with lag-1 autocorrelation `r`:
/// `n·(1 − r)/(1 + r)` for `r > 0`, at least 2 and at most `n`.
pub fn effective_n(n: usize, r: f64) -> f64 {
    let n = n as f64;
    if r > 0.0 && r < 1.0 {
        (n * (1.0 - r) / (1.0 + r)).clamp(2.0f64.min(n), n)
    } else if r >= 1.0 {
        2.0f64.min(n)
    } else {
        n
    }
}

fn half_width(se: f64, df: f64, level: f64) -> f64 {
    if se == 0.0 {
        0.0
    } else {
        t_ppf(0.5 + level / 2.0, df) * se
    }
}

/// One series of autocorrelated windows as a side.
fn series_side(xs: &[f64], level: f64) -> Side {
    let (m, s, r) = (mean(xs), sd(xs), lag1(xs));
    let n_eff = effective_n(xs.len(), r);
    let se = s / n_eff.sqrt();
    let df = (n_eff - 1.0).max(1.0);
    Side {
        n: xs.len(),
        mean: m,
        sd: s,
        r1: r,
        n_eff,
        se,
        df,
        half_width: half_width(se, df, level),
    }
}

/// Compares the real windows of one KPI with the simulated windows of the same KPI, one
/// vector per replication, at confidence `level` (0.95). Values that are not finite are
/// dropped. `None` with fewer than two real windows, or fewer than two simulated ones.
pub fn compare(real: &[f64], simulated: &[Vec<f64>], level: f64) -> Option<Comparison> {
    if !(level > 0.0 && level < 1.0) {
        return None;
    }
    let real: Vec<f64> = real.iter().copied().filter(|x| x.is_finite()).collect();
    let reps: Vec<Vec<f64>> = simulated
        .iter()
        .map(|r| r.iter().copied().filter(|x| x.is_finite()).collect())
        .filter(|r: &Vec<f64>| !r.is_empty())
        .collect();
    let all: Vec<f64> = reps.iter().flatten().copied().collect();
    if real.len() < 2 || all.len() < 2 {
        return None;
    }
    let r = series_side(&real, level);
    let s = if reps.len() >= 2 {
        // Independent replications: the mean of the replication means, weighted by their
        // windows (all the same in a simulated run).
        let means: Vec<f64> = reps.iter().map(|x| mean(x)).collect();
        let se = sd(&means) / (means.len() as f64).sqrt();
        let df = (means.len() - 1) as f64;
        let (num, den) = reps.iter().fold((0.0, 0.0), |a, x| {
            let (n, d) = lag1_sums(x);
            (a.0 + n, a.1 + d)
        });
        let r1 = if den > 0.0 { num / den } else { 0.0 };
        Side {
            n: all.len(),
            mean: mean(&all),
            sd: sd(&all),
            r1,
            n_eff: effective_n(all.len(), r1),
            se,
            df,
            half_width: half_width(se, df, level),
        }
    } else {
        series_side(&all, level)
    };
    let difference = r.mean - s.mean;
    let se = (r.se.powi(2) + s.se.powi(2)).sqrt();
    let (df, t, p_value, ci) = if se > 0.0 {
        let df = se.powi(4) / (r.se.powi(4) / r.df + s.se.powi(4) / s.df);
        let t = difference / se;
        let p = (2.0 * (1.0 - t_cdf(t.abs(), df))).clamp(0.0, 1.0);
        let h = t_ppf(0.5 + level / 2.0, df) * se;
        (df, t, p, (difference - h, difference + h))
    } else {
        // No spread on either side: equal or not, with nothing to estimate.
        let equal = difference.abs() <= 1e-12 * (1.0 + r.mean.abs());
        let t = if equal {
            0.0
        } else {
            f64::INFINITY.copysign(difference)
        };
        let p = if equal { 1.0 } else { 0.0 };
        (r.df + s.df, t, p, (difference, difference))
    };
    let ks = ks_two_sample(&real, &all)?;
    let (relative_error, relative_error_ci) = if r.mean != 0.0 {
        let g = (s.mean - r.mean) / r.mean.abs();
        let var = s.se.powi(2) / r.mean.powi(2) + s.mean.powi(2) * r.se.powi(2) / r.mean.powi(4);
        let h = if var > 0.0 {
            t_ppf(0.5 + level / 2.0, df) * var.sqrt()
        } else {
            0.0
        };
        (Some(g), Some((g - h, g + h)))
    } else {
        (None, None)
    };
    Some(Comparison {
        level,
        real: r,
        simulated: s,
        replications: reps.len(),
        difference,
        se,
        df,
        t,
        p_value,
        ci,
        ks_d: ks.d,
        ks_at: ks.at,
        ks_p: ks_two_sample_p(ks.d, r.n_eff, s.n_eff),
        relative_error,
        relative_error_ci,
    })
}

/// Benjamini-Hochberg: which of the p-values are rejected at false discovery rate `q`.
pub fn benjamini_hochberg(p: &[f64], q: f64) -> Vec<bool> {
    let m = p.len();
    let mut order: Vec<usize> = (0..m).collect();
    order.sort_by(|&a, &b| p[a].total_cmp(&p[b]).then(a.cmp(&b)));
    let mut cut = 0;
    for (rank, &i) in order.iter().enumerate() {
        if p[i] <= q * (rank + 1) as f64 / m as f64 {
            cut = rank + 1;
        }
    }
    let mut out = vec![false; m];
    for &i in &order[..cut] {
        out[i] = true;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autocorrelation_and_effective_n() {
        // 1, 2, 3, 4, 5: mean 3; cross products 2 + 0 + 0 + 2 = 4 over 10.
        assert!((lag1(&[1.0, 2.0, 3.0, 4.0, 5.0]) - 0.4).abs() < 1e-12);
        assert_eq!(lag1(&[1.0, 2.0]), 0.0);
        assert_eq!(lag1(&[3.0, 3.0, 3.0, 3.0]), 0.0);
        // 40 windows with r = 0.25: 40·0.75/1.25 = 24.
        assert!((effective_n(40, 0.25) - 24.0).abs() < 1e-12);
        // A negative autocorrelation does not add information.
        assert_eq!(effective_n(40, -0.3), 40.0);
        assert_eq!(effective_n(40, 0.999), 2.0);
    }

    #[test]
    fn by_hand_without_autocorrelation() {
        // Real: 10, 12, 8, 12, 8, 10 (mean 10, sd √3.2, r < 0: n_ef = 6).
        let real = [10.0, 12.0, 8.0, 12.0, 8.0, 10.0];
        // Three replications with means 13, 14, 15.
        let sim = vec![vec![12.0, 14.0], vec![13.0, 15.0], vec![14.0, 16.0]];
        let c = compare(&real, &sim, 0.95).unwrap();
        assert_eq!((c.real.n, c.simulated.n, c.replications), (6, 6, 3));
        assert!((c.real.mean - 10.0).abs() < 1e-12);
        assert!(c.real.r1 < 0.0);
        assert_eq!(c.real.n_eff, 6.0);
        let se_r = (3.2f64 / 6.0).sqrt();
        assert!((c.real.se - se_r).abs() < 1e-12);
        // Replication means 13, 14, 15: sd 1, se 1/√3, 2 degrees of freedom.
        assert!((c.simulated.mean - 14.0).abs() < 1e-12);
        let se_s = 1.0 / 3.0f64.sqrt();
        assert!((c.simulated.se - se_s).abs() < 1e-12);
        assert_eq!(c.simulated.df, 2.0);
        // t(0.975; 2) = 4.3027.
        assert!((c.simulated.half_width - 4.302_653 * se_s).abs() < 1e-5);
        assert!((c.difference + 4.0).abs() < 1e-12);
        let se = (se_r * se_r + se_s * se_s).sqrt();
        assert!((c.se - se).abs() < 1e-12);
        let df = se.powi(4) / (se_r.powi(4) / 5.0 + se_s.powi(4) / 2.0);
        assert!((c.df - df).abs() < 1e-9);
        assert!((c.t + 4.0 / se).abs() < 1e-9);
        assert!(c.p_value < 0.01, "{}", c.p_value);
        assert!(c.ci.1 < 0.0, "{:?}", c.ci);
        // The model says 40 % more than the plant shows.
        assert!((c.relative_error.unwrap() - 0.4).abs() < 1e-12);
        let (lo, hi) = c.relative_error_ci.unwrap();
        assert!(lo > 0.0 && hi > 0.4, "{lo} {hi}");
        // At 12 every real window is in and only one simulated window is: D = 1 − 1/6.
        assert!((c.ks_d - 5.0 / 6.0).abs() < 1e-12);
        assert_eq!(c.ks_at, 12.0);
        // Twice as precise takes four times the windows.
        let now = c.real.relative_half_width().unwrap();
        assert_eq!(c.windows_for(now / 2.0), Some(24));
        assert_eq!(c.windows_for(0.0), None);
    }

    #[test]
    fn equal_sides_and_constant_sides() {
        let real: Vec<f64> = (0..30).map(|i| f64::from((i * 7) % 11)).collect();
        let sim: Vec<Vec<f64>> = (0..5)
            .map(|k| (0..30).map(|i| f64::from(((i + k) * 7) % 11)).collect())
            .collect();
        let c = compare(&real, &sim, 0.95).unwrap();
        assert!(c.p_value > 0.3, "{}", c.p_value);
        assert!(c.ks_p > 0.3, "{}", c.ks_p);
        assert!(c.ci.0 < 0.0 && c.ci.1 > 0.0);
        // No spread at all: equal means give p = 1, different means p = 0.
        let same = compare(&[2.0; 4], &[vec![2.0; 3], vec![2.0; 3]], 0.95).unwrap();
        assert_eq!((same.p_value, same.t, same.ci), (1.0, 0.0, (0.0, 0.0)));
        let off = compare(&[2.0; 4], &[vec![3.0; 3], vec![3.0; 3]], 0.95).unwrap();
        assert_eq!(off.p_value, 0.0);
        assert_eq!(off.relative_error, Some(0.5));
        // A zero real mean has no relative error; too little data has no comparison.
        let zero = compare(&[0.0, 0.0, 0.0], &[vec![0.0, 1.0], vec![1.0, 0.0]], 0.95).unwrap();
        assert_eq!(zero.relative_error, None);
        assert_eq!(zero.windows_for(0.05), None);
        assert!(compare(&[1.0], &sim, 0.95).is_none());
        assert!(compare(&real, &[], 0.95).is_none());
        assert!(compare(&real, &sim, 1.5).is_none());
        // One replication: the simulated windows are a series, like the real ones.
        let one = compare(&real, &sim[..1], 0.95).unwrap();
        assert_eq!(one.replications, 1);
        assert!(one.simulated.se > 0.0);
    }

    #[test]
    fn a_positive_autocorrelation_widens_the_interval() {
        // A slow wave: neighbours are alike.
        let real: Vec<f64> = (0..60).map(|i| (f64::from(i) / 6.0).sin()).collect();
        let sim: Vec<Vec<f64>> = vec![real.clone(), real.iter().map(|x| -x).collect()];
        let c = compare(&real, &sim, 0.95).unwrap();
        assert!(c.real.r1 > 0.8, "{}", c.real.r1);
        assert!(c.real.n_eff < 10.0, "{}", c.real.n_eff);
        let naive = c.real.sd / (c.real.n as f64).sqrt();
        assert!(c.real.se > 2.0 * naive);
    }

    #[test]
    fn benjamini_hochberg_by_hand() {
        // m = 4, q = 0.10: thresholds 0.025, 0.05, 0.075, 0.10.
        assert_eq!(
            benjamini_hochberg(&[0.04, 0.5, 0.001, 0.06], 0.10),
            [true, false, true, true]
        );
        assert_eq!(benjamini_hochberg(&[0.2, 0.9], 0.10), [false, false]);
        assert!(benjamini_hochberg(&[], 0.10).is_empty());
    }
}
