//! A/A repeatability screen for paired FPS runs.
//!
//! Each pair is `(a, b)` average FPS from two runs of the same configuration.
//! The paired change is `100 * (b / a - 1)`. The screen is conservative: any
//! missing or unusable pair makes the result unstable.

use serde::Serialize;

/// Minimum number of pairs before an A/A result can be called stable.
pub const MIN_PAIRS: usize = 3;
/// Median absolute A/A change (percent) must be strictly below this.
pub const STABLE_MEDIAN_ABS_PCT: f64 = 3.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Assessment {
    /// Pairs supplied by the caller.
    pub supplied: usize,
    /// Pairs expected by the schedule.
    pub expected: usize,
    /// Pairs with finite, positive FPS on both sides.
    pub valid: usize,
    /// Median of absolute paired changes, in percent.
    pub median_abs_pct: Option<f64>,
    /// Median signed paired change, in percent.
    pub median_pct: Option<f64>,
    /// Smallest and largest signed paired change, in percent. This is the
    /// observed range, not a statistical confidence interval.
    pub range_pct: Option<(f64, f64)>,
    /// True only when complete, at least three pairs and median absolute < 3%.
    pub stable: bool,
}

fn median(sorted: &[f64]) -> Option<f64> {
    let n = sorted.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(sorted[n / 2]),
        _ => Some(sorted[n / 2 - 1].midpoint(sorted[n / 2])),
    }
}

fn sorted_median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(|x, y| x.total_cmp(y));
    median(&values)
}

/// Assess A/A repeatability from paired FPS values.
pub fn assess(pairs: &[(f64, f64)], expected: usize) -> Assessment {
    let changes: Vec<f64> = pairs
        .iter()
        .filter(|(a, b)| a.is_finite() && b.is_finite() && *a > 0.0 && *b > 0.0)
        .map(|(a, b)| 100.0 * (b / a - 1.0))
        .filter(|change| change.is_finite())
        .collect();
    let valid = changes.len();
    let median_pct = sorted_median(changes.clone());
    let median_abs_pct = sorted_median(changes.iter().map(|c| c.abs()).collect());
    let range_pct = if changes.is_empty() {
        None
    } else {
        let lo = changes.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = changes.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        Some((lo, hi))
    };
    let complete = expected > 0 && pairs.len() == expected && valid == expected;
    let stable =
        complete && valid >= MIN_PAIRS && median_abs_pct.is_some_and(|m| m < STABLE_MEDIAN_ABS_PCT);
    Assessment {
        supplied: pairs.len(),
        expected,
        valid,
        median_abs_pct,
        median_pct,
        range_pct,
        stable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Option<f64>, b: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() < 1e-9)
    }

    #[test]
    fn stable_when_complete_and_quiet() {
        let r = assess(&[(100.0, 101.0), (100.0, 98.0), (100.0, 100.5)], 3);
        assert!(r.stable);
        assert!(close(r.median_abs_pct, 1.0));
        assert!(close(r.median_pct, 0.5));
        let (lo, hi) = r.range_pct.unwrap();
        assert!(close(Some(lo), -2.) && close(Some(hi), 1.));
    }

    #[test]
    fn threshold_is_strict() {
        let r = assess(&[(100.0, 103.0), (100.0, 103.0), (100.0, 103.0)], 3);
        assert!(!r.stable);
    }

    #[test]
    fn fewer_than_three_pairs_is_unstable() {
        let r = assess(&[(100.0, 100.0), (100.0, 101.0)], 2);
        assert!(!r.stable);
        assert!(close(r.median_abs_pct, 0.5));
    }

    #[test]
    fn incomplete_schedule_is_unstable() {
        let r = assess(&[(100.0, 100.0); 3], 4);
        assert!(!r.stable);
        assert_eq!(r.supplied, 3);
    }

    #[test]
    fn extra_pairs_are_not_complete() {
        assert!(!assess(&[(100.0, 100.0); 5], 4).stable);
    }

    #[test]
    fn invalid_pair_blocks_stability() {
        let r = assess(
            &[
                (100.0, 100.0),
                (0.0, 50.0),
                (100.0, f64::NAN),
                (100.0, 100.0),
            ],
            4,
        );
        assert!(!r.stable);
        assert_eq!(r.valid, 2);
        assert!(close(r.median_abs_pct, 0.0));
    }

    #[test]
    fn empty_input_has_no_statistics() {
        let r = assess(&[], 0);
        assert!(!r.stable);
        assert_eq!(r.median_abs_pct, None);
        assert_eq!(r.median_pct, None);
        assert_eq!(r.range_pct, None);
    }

    #[test]
    fn black_forest_aa_is_unstable() {
        let r = assess(
            &[
                (176.28, 101.16),
                (197.06, 200.54),
                (96.08, 182.77),
                (171.45, 182.66),
            ],
            4,
        );
        assert!(!r.stable);
        assert!(r.median_abs_pct.is_some_and(|m| (m - 24.58).abs() < 0.05));
    }

    #[test]
    fn median_uses_signed_and_absolute_values_separately() {
        let r = assess(&[(100.0, 90.0), (100.0, 110.0), (100.0, 100.0)], 3);
        assert!(close(r.median_pct, 0.0));
        assert!(close(r.median_abs_pct, 10.0));
        assert!(!r.stable);
    }

    #[test]
    fn serializes() {
        let r = assess(&[(100.0, 100.0); 3], 3);
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["stable"], true);
        assert_eq!(v["expected"], 3);
    }
}
