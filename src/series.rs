//! Manual trial order and paired descriptive statistics. No game writes.
use crate::{
    metrics::MIN_TAIL_INTERVALS,
    report::{Run, compare},
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

fn check(pairs: u32) -> Result<(), String> {
    if !(1..=20).contains(&pairs) {
        return Err("choose 1 to 20 pairs per phase".into());
    }
    Ok(())
}

pub fn schedule(pairs: u32, seconds: u32, budget: u32) -> Result<Value, String> {
    check(pairs)?;
    if !(1..=480).contains(&budget) || !(1..=28800).contains(&seconds) {
        return Err("expected 1-480 minutes and 1-28800 seconds per run".into());
    }
    let needed = (4 * pairs + 4) * seconds;
    if needed > budget * 60 {
        return Err(format!(
            "insufficient budget: need {needed} seconds including warmups and stock"
        ));
    }
    let mut order = vec![
        "warm stock".to_string(),
        "stock.json".into(),
        "warm native low".into(),
    ];
    for i in 1..=pairs {
        order.extend([format!("aa-{i}-a.json"), format!("aa-{i}-b.json")]);
    }
    order.push("warm candidate".into());
    for i in 1..=pairs {
        let mut pair = [format!("ab-{i}-a.json"), format!("ab-{i}-b.json")];
        if i % 2 == 0 {
            pair.reverse();
        }
        order.extend(pair);
    }
    Ok(
        json!({"seconds_per_slot":seconds,"estimated_seconds":needed,"budget_minutes":budget,"order":order,
    "instructions":"Manual only. A is native low. B in AB changes one verified setting. Stop at the deadline and retain imports. Restore isolated settings after each trial."}),
    )
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    let n = values.len();
    (values[n / 2] + values[(n - 1) / 2]) / 2.
}

pub fn analyze(dir: &Path, pairs: u32) -> Result<Value, String> {
    check(pairs)?;
    let mut ids = BTreeSet::new();
    let mut short = false;
    let mut load = |name: &str| -> Result<Run, String> {
        let r = Run::load(&dir.join(format!("{name}.json"))).map_err(|e| format!("{name}: {e}"))?;
        if !ids.insert(r.manifest.run_id.clone()) {
            return Err("duplicate run ID".into());
        }
        short |= r.trace.intervals.len() < MIN_TAIL_INTERVALS;
        Ok(r)
    };
    let control = load("aa-1-a")?;
    if !control.manifest.treatment_keys.is_empty() {
        return Err("A must be an untreated control".into());
    }
    let mut treatment = None;
    let mut rows = Vec::new();
    let mut noise = Vec::new();
    let mut tail_noise = Vec::new();
    let mut fps = Vec::new();
    let mut tail = Vec::new();
    for phase in ["aa", "ab"] {
        for i in 1..=pairs {
            let other;
            let a = if phase == "aa" && i == 1 {
                &control
            } else {
                other = load(&format!("{phase}-{i}-a"))?;
                if !other.manifest.treatment_keys.is_empty() {
                    return Err("A must be untreated".into());
                }
                compare(&control, &other)?;
                &other
            };
            let b = load(&format!("{phase}-{i}-b"))?;
            let report = compare(a, &b)?;
            let changes = &report["changes"];
            let gain = report["fps_change_pct"].as_f64().unwrap();
            let regression = -report["p99_time_reduction_pct"].as_f64().unwrap();
            if phase == "aa" {
                if !b.manifest.treatment_keys.is_empty() {
                    return Err("A/A settings changed".into());
                }
                noise.push(gain.abs());
                tail_noise.push(regression.abs());
            } else {
                if b.manifest.treatment_keys.len() != 1
                    || treatment.get_or_insert_with(|| changes.clone()) != changes
                {
                    return Err("A/B requires one consistent treatment".into());
                }
                fps.push(gain);
                tail.push(regression);
            }
            rows.push(json!({"phase":phase,"pair":i,"a":a.manifest.run_id,"b":b.manifest.run_id,
                "fps_change_pct":gain,"p99_regression_pct":regression,
                "fps":[report["baseline"]["metrics"]["average_fps"],report["candidate"]["metrics"]["average_fps"]],
                "p99_ms":[report["baseline"]["metrics"]["p99_ms"],report["candidate"]["metrics"]["p99_ms"]]}));
        }
    }
    let aa = median(&mut noise);
    let aa_tail = median(&mut tail_noise);
    let gain = median(&mut fps);
    let regression = median(&mut tail);
    Ok(
        json!({"evidence":control.manifest.evidence,"pairs":rows,"changes":treatment,
        "aa_median_abs_fps_pct":aa,"aa_median_abs_p99_pct":aa_tail,
        "fps_screen_threshold_pct":5f64.max(2.*aa),"p99_tolerance_pct":5f64.max(2.*aa_tail),
        "median_fps_change_pct":gain,"fps_range_pct":[fps[0],fps.last()],
        "median_p99_regression_pct":regression,"p99_range_pct":[tail[0],tail.last()],
        "wins":fps.iter().filter(|&&g|g>0.).count(),"short_trace":short,"fewer_than_five_pairs":pairs<5,
        "verdict":"Descriptive only. Check stock, run order, failures, stalls, visuals and held-out trials separately."}),
    )
}

#[test]
fn exact_budget_and_order() {
    let s = schedule(5, 90, 36).unwrap();
    assert_eq!(s["order"].as_array().unwrap().len(), 24);
    assert_eq!(s["order"][16], "ab-2-b.json");
    assert!(schedule(5, 90, 35).is_err());
    assert!(schedule(u32::MAX, 90, 36).is_err());
    assert_eq!(median(&mut [2., 9., 1., 4.]), 3.);
}
