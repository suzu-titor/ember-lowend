//! Deterministic frame-interval arithmetic (docs/EMBER_ENGINEERING.md section 6).
//!
//! Input is a slice of strictly positive, finite frame intervals in milliseconds
//! in capture order, covering one declared window. Nothing here reads files or
//! the clock, and the same input always produces bit-identical output.

use serde::{Deserialize, Serialize};

/// Minimum valid intervals before tail metrics may decide a winner (section 6).
pub const MIN_TAIL_INTERVALS: usize = 1_000;
/// First long-frame threshold in milliseconds (strictly above).
pub const LONG_FRAME_MS: f64 = 50.0;
/// Second long-frame threshold in milliseconds (strictly above).
pub const VERY_LONG_FRAME_MS: f64 = 100.0;

/// Metrics for one run window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metrics {
    /// Number of intervals `N`.
    pub intervals: usize,
    /// `sum(t)` in milliseconds.
    pub total_ms: f64,
    /// Target used for the budget metrics.
    pub target_fps: u32,
    /// `1000 / target_fps` in milliseconds.
    pub budget_ms: f64,
    /// `1000 * N / sum(t)`. Never an average of instantaneous FPS.
    pub average_fps: f64,
    /// Nearest-rank percentiles, `ceil(p * N)` one-based. Lower is better.
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    /// Convention: `1000 / mean(slowest ceil(0.01 * N) intervals)`.
    /// This is not the reciprocal of P99.
    pub low_1_fps: f64,
    /// How many of the slowest intervals the 1% low averaged.
    pub low_1_count: usize,
    /// Intervals strictly above the budget.
    pub budget_misses: usize,
    /// `budget_misses / N`.
    pub budget_miss_fraction: f64,
    /// `sum(max(0, t - budget))` in milliseconds.
    pub budget_excess_ms: f64,
    /// `budget_excess_ms / total_ms`.
    pub time_over_budget: f64,
    /// Intervals strictly above 50 ms.
    pub long_frames_50: usize,
    /// Intervals strictly above 100 ms.
    pub long_frames_100: usize,
    /// Long-frame counts per minute of captured time (`total_ms / 60000`).
    pub long_frames_50_per_min: f64,
    pub long_frames_100_per_min: f64,
    /// The slowest interval in milliseconds.
    pub worst_ms: f64,
    /// Set when the sample is too short to decide a winner on tail metrics.
    pub warning: Option<String>,
}

/// Sum with Neumaier compensation. Order-dependent but fully deterministic.
fn sum(values: &[f64]) -> f64 {
    let mut s = 0.0_f64;
    let mut c = 0.0_f64;
    for &v in values {
        let t = s + v;
        if s.abs() >= v.abs() {
            c += (s - t) + v;
        } else {
            c += (v - t) + s;
        }
        s = t;
    }
    s + c
}

/// Nearest-rank value for integer percent `pct` of a sorted slice.
/// One-based rank is `ceil(pct * n / 100)`, computed in integers so that
/// boundaries such as 99% of 100 samples are exact.
fn nearest_rank(sorted: &[f64], pct: usize) -> f64 {
    let rank = (pct * sorted.len()).div_ceil(100).max(1);
    sorted[rank - 1]
}

/// Compute every section 6 metric. Rejects empty input, a zero target and any
/// interval that is not strictly positive and finite, naming the offender.
pub fn compute(intervals: &[f64], target_fps: u32) -> Result<Metrics, String> {
    if target_fps == 0 {
        return Err("target_fps must be greater than zero".to_string());
    }
    if intervals.is_empty() {
        return Err("no intervals: at least one frame interval is required".to_string());
    }
    for (i, &t) in intervals.iter().enumerate() {
        if !t.is_finite() {
            return Err(format!("interval #{} is not finite ({t})", i + 1));
        }
        if t <= 0.0 {
            return Err(format!(
                "interval #{} must be strictly positive ({t} ms)",
                i + 1
            ));
        }
        if !(1e-6..=86_400_000.0).contains(&t) {
            return Err(format!("interval #{} outside 1 ns to 24 h", i + 1));
        }
    }

    let n = intervals.len();
    let total_ms = sum(intervals);
    if !total_ms.is_finite() {
        return Err("sum of intervals overflowed".to_string());
    }

    let mut sorted = intervals.to_vec();
    sorted.sort_unstable_by(f64::total_cmp);

    let low_count = n.div_ceil(100).max(1);
    let low_mean = sum(&sorted[n - low_count..]) / low_count as f64;

    let budget_ms = 1000.0 / f64::from(target_fps);
    let mut budget_misses = 0usize;
    let mut long_50 = 0usize;
    let mut long_100 = 0usize;
    let mut excess = Vec::new();
    for &t in intervals {
        if t > budget_ms {
            budget_misses += 1;
            excess.push(t - budget_ms);
        }
        if t > LONG_FRAME_MS {
            long_50 += 1;
        }
        if t > VERY_LONG_FRAME_MS {
            long_100 += 1;
        }
    }
    let budget_excess_ms = sum(&excess);
    let minutes = total_ms / 60_000.0;

    let warning = (n < MIN_TAIL_INTERVALS).then(|| {
        format!(
            "only {n} valid intervals; at least {MIN_TAIL_INTERVALS} are required before tail \
             metrics (P95, P99, 1% low, long frames) may decide a winner. Treat this as a summary."
        )
    });

    Ok(Metrics {
        intervals: n,
        total_ms,
        target_fps,
        budget_ms,
        average_fps: 1000.0 * n as f64 / total_ms,
        p50_ms: nearest_rank(&sorted, 50),
        p95_ms: nearest_rank(&sorted, 95),
        p99_ms: nearest_rank(&sorted, 99),
        low_1_fps: 1000.0 / low_mean,
        low_1_count: low_count,
        budget_misses,
        budget_miss_fraction: budget_misses as f64 / n as f64,
        budget_excess_ms,
        time_over_budget: budget_excess_ms / total_ms,
        long_frames_50: long_50,
        long_frames_100: long_100,
        long_frames_50_per_min: long_50 as f64 / minutes,
        long_frames_100_per_min: long_100 as f64 / minutes,
        worst_ms: sorted[n - 1],
        warning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    fn synthetic() -> Vec<f64> {
        let mut v = vec![30.0; 99];
        v.push(100.0);
        v
    }

    #[test]
    fn synthetic_vector_from_the_protocol() {
        let m = compute(&synthetic(), 30).unwrap();
        assert_eq!(m.intervals, 100);
        close(m.total_ms, 3070.0);
        close(m.average_fps, 1000.0 * 100.0 / 3070.0);
        assert!((m.average_fps - 32.5733).abs() < 5e-5);
        close(m.p50_ms, 30.0);
        close(m.p95_ms, 30.0);
        close(m.p99_ms, 30.0);
        close(m.low_1_fps, 10.0);
        assert_eq!(m.low_1_count, 1);
        assert_eq!(m.long_frames_50, 1);
        assert_eq!(m.long_frames_100, 0);
        assert_eq!(m.budget_misses, 1);
        close(m.budget_miss_fraction, 0.01);
        close(m.budget_ms, 1000.0 / 30.0);
        close(m.budget_excess_ms, 100.0 - 1000.0 / 30.0);
        close(m.time_over_budget, (100.0 - 1000.0 / 30.0) / 3070.0);
        close(m.worst_ms, 100.0);
        // 1 long frame in 3.07 s
        close(m.long_frames_50_per_min, 1.0 / (3070.0 / 60_000.0));
        close(m.long_frames_100_per_min, 0.0);
        assert!(
            m.warning
                .as_deref()
                .unwrap()
                .contains("100 valid intervals")
        );
    }

    #[test]
    fn constant_intervals() {
        let v = vec![16.0; 2000];
        let m = compute(&v, 60).unwrap();
        close(m.average_fps, 62.5);
        close(m.p50_ms, 16.0);
        close(m.p99_ms, 16.0);
        close(m.low_1_fps, 62.5);
        assert_eq!(m.low_1_count, 20);
        assert_eq!(m.budget_misses, 0);
        close(m.time_over_budget, 0.0);
        close(m.budget_excess_ms, 0.0);
        assert_eq!(m.warning, None);
    }

    #[test]
    fn single_interval() {
        let m = compute(&[25.0], 30).unwrap();
        close(m.p50_ms, 25.0);
        close(m.p99_ms, 25.0);
        close(m.low_1_fps, 40.0);
        close(m.average_fps, 40.0);
        assert!(m.warning.is_some());
    }

    #[test]
    fn nearest_rank_at_100_samples() {
        // Shuffled 1..=100 so sorting is exercised.
        let mut v: Vec<f64> = (1..=100).map(f64::from).collect();
        v.reverse();
        v.swap(3, 77);
        let m = compute(&v, 30).unwrap();
        close(m.p50_ms, 50.0);
        close(m.p95_ms, 95.0);
        close(m.p99_ms, 99.0);
        // slowest ceil(1.00) = 1 interval
        assert_eq!(m.low_1_count, 1);
        close(m.low_1_fps, 10.0);
    }

    #[test]
    fn nearest_rank_at_101_samples() {
        let v: Vec<f64> = (1..=101).map(f64::from).collect();
        let m = compute(&v, 30).unwrap();
        // ceil(50.5)=51, ceil(95.95)=96, ceil(99.99)=100
        close(m.p50_ms, 51.0);
        close(m.p95_ms, 96.0);
        close(m.p99_ms, 100.0);
        // slowest ceil(1.01) = 2 intervals: mean(101, 100)
        assert_eq!(m.low_1_count, 2);
        close(m.low_1_fps, 1000.0 / 100.5);
    }

    #[test]
    fn unequal_durations_are_not_averaged_per_frame() {
        // 10 ms and 40 ms: instantaneous FPS average would be 62.5, true is 40.
        let m = compute(&[10.0, 40.0], 30).unwrap();
        close(m.average_fps, 40.0);
    }

    #[test]
    fn ties_do_not_change_ranks() {
        let v = vec![20.0, 20.0, 20.0, 50.0, 50.0, 50.0, 50.0, 20.0, 20.0, 20.0];
        let m = compute(&v, 30).unwrap();
        close(m.p50_ms, 20.0);
        close(m.p95_ms, 50.0);
        close(m.p99_ms, 50.0);
        assert_eq!(m.low_1_count, 1);
        close(m.low_1_fps, 20.0);
    }

    #[test]
    fn thresholds_are_strict() {
        // exactly 50 ms is not a long frame; exactly 100 ms is not above 100.
        // target 20 FPS has a 50 ms budget, so 50 ms is not a miss either.
        let m = compute(&[50.0, 100.0, 50.0], 20).unwrap();
        assert_eq!(m.long_frames_50, 1);
        assert_eq!(m.long_frames_100, 0);
        assert_eq!(m.budget_misses, 1);
        close(m.budget_excess_ms, 50.0);
        let m = compute(&[50.000001, 100.000001], 20).unwrap();
        assert_eq!(m.long_frames_50, 2);
        assert_eq!(m.long_frames_100, 1);
        assert_eq!(m.budget_misses, 2);
    }

    #[test]
    fn decimal_durations() {
        let v = [16.667, 16.666, 16.668, 33.333];
        let m = compute(&v, 60).unwrap();
        close(m.total_ms, 83.334);
        close(m.average_fps, 4000.0 / 83.334);
        // budget 16.6666..: 16.667, 16.668 and 33.333 miss, 16.666 does not.
        assert_eq!(m.budget_misses, 3);
    }

    #[test]
    fn long_frame_rates_per_minute() {
        // 60 s of 1000 ms intervals: 60 long frames over 1 minute.
        let m = compute(&vec![1000.0; 60], 30).unwrap();
        assert_eq!(m.long_frames_100, 60);
        close(m.long_frames_100_per_min, 60.0);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(compute(&[], 30).unwrap_err().contains("no intervals"));
        assert!(compute(&[1.0], 0).unwrap_err().contains("target_fps"));
        for (bad, text) in [
            (f64::NAN, "not finite"),
            (f64::INFINITY, "not finite"),
            (f64::NEG_INFINITY, "not finite"),
            (0.0, "strictly positive"),
            (-0.0, "strictly positive"),
            (-1.5, "strictly positive"),
        ] {
            let e = compute(&[16.0, bad, 16.0], 30).unwrap_err();
            assert!(e.contains("#2") && e.contains(text), "{e}");
        }
        // sum overflow is reported, not propagated as infinity
        assert!(compute(&[f64::MAX, f64::MAX], 30).is_err());
    }

    #[test]
    fn deterministic_and_input_untouched() {
        let v = vec![33.3, 16.7, 50.1, 16.6, 120.0, 16.7];
        let copy = v.clone();
        let a = compute(&v, 30).unwrap();
        let b = compute(&v, 30).unwrap();
        assert_eq!(a, b);
        assert_eq!(v, copy);
    }

    #[test]
    fn json_round_trip_is_lossless() {
        let m = compute(&synthetic(), 30).unwrap();
        let s = serde_json::to_string(&m).unwrap();
        let back: Metrics = serde_json::from_str(&s).unwrap();
        assert_eq!(m, back);
    }
}
