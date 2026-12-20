//! SuperTuxKart adapter (M2): capability discovery and dry-run planning.
//!
//! Only `--exe` executes anything: the explicitly selected, absolute
//! `supertuxkart[.exe]` path with `--help` / `--version`, argument arrays,
//! no stdin, bounded output and a timeout. Recorded help text is parsed
//! offline and can never start a process. `plan` never writes or launches.

use serde_json::{Value, json};
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

pub const ADAPTER_VERSION: &str = "0.1";
const HELP_LIMIT: u64 = 64 * 1024;
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
/// Conservative wall-clock ceiling for one launch + Black Forest replay + exit.
const MINUTES_PER_RUN: u32 = 3;
/// Two control runs (A/A noise) plus one candidate recheck.
const OVERHEAD_RUNS: u32 = 3;

/// Switches this adapter understands, with the single-variable change it plans.
/// (switch, takes value, knob, candidate args or None when control-only)
const KNOWN: &[(&str, bool, &str, Option<&[&str]>)] = &[
    ("benchmark", false, "benchmark", None),
    (
        "screensize",
        true,
        "resolution",
        Some(&["--screensize=960x540"]),
    ),
    ("shadows", true, "shadows", Some(&["--shadows=0"])),
    ("disable-ssao", false, "ssao", Some(&["--disable-ssao"])),
    ("disable-mlaa", false, "mlaa", Some(&["--disable-mlaa"])),
    (
        "disable-motion-blur",
        false,
        "motion_blur",
        Some(&["--disable-motion-blur"]),
    ),
];

/// Strictly parse help text: only indented lines whose first token is
/// `--name` or `--name=ARG` with `[a-z0-9-]` names count as switches.
pub fn parse_help(text: &str) -> Result<Vec<(String, bool)>, String> {
    if text.contains('\0') {
        return Err("help text contains NUL bytes".into());
    }
    let mut out: Vec<(String, bool)> = Vec::new();
    for line in text.lines() {
        if !line.starts_with([' ', '\t']) {
            continue;
        }
        let mut words = line.split_whitespace();
        let first = words.next().unwrap_or_default();
        let Some(tok) = (if matches!(first.as_bytes(), [b'-', b'a'..=b'z', b',']) {
            words.next()
        } else {
            Some(first)
        }) else {
            continue;
        };
        let Some(rest) = tok.strip_prefix("--") else {
            continue;
        };
        let (name, takes) = match rest.split_once('=') {
            Some((n, v)) if !v.is_empty() => (n, true),
            Some(_) => continue,
            None => (rest, false),
        };
        let valid = !name.is_empty()
            && name.len() <= 64
            && !name.starts_with('-')
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if valid && !out.iter().any(|(n, _)| n == name) {
            out.push((name.to_string(), takes));
        }
    }
    if out.is_empty() {
        return Err("no recognizable --switch lines in help text".into());
    }
    Ok(out)
}

fn read_help_file(path: &Path) -> Result<String, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("open help file: {e}"))?;
    if !f
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= HELP_LIMIT)
    {
        return Err(format!(
            "expected regular help file up to {HELP_LIMIT} bytes"
        ));
    }
    let mut bytes = Vec::new();
    f.take(HELP_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > HELP_LIMIT {
        return Err("help file too large".into());
    }
    String::from_utf8(bytes).map_err(|_| "help file is not UTF-8".into())
}

/// Only check named system locations. A match is never authority to execute.
pub fn discover() -> Value {
    #[cfg(windows)]
    let roots = ["ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(|key| std::env::var_os(key).map(|root| (key, std::path::PathBuf::from(root))));
    #[cfg(not(windows))]
    let roots = [
        "/usr/games",
        "/usr/bin",
        "/usr/local/bin",
        "/usr/local/games",
    ]
    .into_iter()
    .map(|key| (key, std::path::PathBuf::from(key)));
    let mut matches = Vec::new();
    for (key, root) in roots {
        let names: &[&str] = if cfg!(windows) {
            &[
                "SuperTuxKart/supertuxkart.exe",
                "SuperTuxKart/bin/supertuxkart.exe",
                "SuperTuxKart/bin-64/supertuxkart.exe",
            ]
        } else {
            &["supertuxkart"]
        };
        for name in names {
            if root.is_absolute() && root.join(name).is_file() {
                matches.push(json!({"root":key,"relative":name}));
            }
        }
    }
    json!({"candidates":matches,"trust":"Unverified locations only. Confirm origin before selecting --exe. Other installations may exist."})
}

/// Validate a user-selected executable without running it.
pub fn check_exe(exe: &Path) -> Result<(), String> {
    if !exe.is_absolute() {
        return Err("--exe must be an absolute path to a trusted SuperTuxKart executable".into());
    }
    let name = exe
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name != "supertuxkart" && name != "supertuxkart.exe" {
        return Err("--exe must name supertuxkart or supertuxkart.exe".into());
    }
    if !std::fs::metadata(exe).is_ok_and(|m| m.is_file()) {
        return Err("executable not found".into());
    }
    Ok(())
}

/// Run a program with an argument array, null stdin, bounded combined output
/// and a timeout. The child is killed on timeout.
fn probe(exe: &Path, args: &[&str], timeout: Duration, limit: u64) -> Result<String, String> {
    let mut child = Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not start probe: {e}"))?;
    let (tx, rx) = mpsc::channel();
    for pipe in [
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let mut p = pipe.take(limit + 1);
            let result = p.read_to_end(&mut buf);
            let _ = tx.send(result.map(|_| buf));
        });
    }
    drop(tx);
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "probe {args:?} timed out after {}s",
                    timeout.as_secs_f32()
                ));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("probe wait failed: {e}"));
            }
        }
    };
    let mut out = Vec::new();
    for _ in 0..2 {
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Ok(b)) => {
                out.extend(b);
            }
            _ => return Err("probe output incomplete".into()),
        }
    }
    if out.len() as u64 > limit {
        return Err(format!("probe {args:?} output exceeded {limit} bytes"));
    }
    if !status.success() {
        return Err(format!("probe {args:?} exited with {status}"));
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn cap(state: &str, evidence: &str) -> Value {
    json!({"state": state, "evidence": evidence})
}

/// Discover capabilities from exactly one of a trusted executable or a
/// recorded help file.
pub fn analyze(exe: Option<&Path>, help: Option<&Path>) -> Result<Value, String> {
    let (text, source, version) = match (exe, help) {
        (Some(_), Some(_)) | (None, None) => {
            return Err("analyze stk needs exactly one of --exe or --help-file".into());
        }
        (None, Some(h)) => (
            read_help_file(h)?,
            "offline-help-file",
            "unknown: offline help text".to_string(),
        ),
        (Some(e), None) => {
            check_exe(e)?;
            let text = probe(e, &["--help"], PROBE_TIMEOUT, HELP_LIMIT)?;
            let version = probe(e, &["--version"], PROBE_TIMEOUT, 4096)
                .ok()
                .and_then(|v| {
                    v.lines()
                        .map(str::trim)
                        .find(|l| {
                            l.to_ascii_lowercase().contains("supertuxkart")
                                && l.contains(|c: char| c.is_ascii_digit())
                                && !l.contains(['/', '\\', '@'])
                        })
                        .map(str::to_string)
                })
                .map(|v| v.chars().filter(|c| !c.is_control()).take(80).collect())
                .unwrap_or_else(|| "unknown: --version probe failed".into());
            (text, "executable-probe", version)
        }
    };
    let switches = parse_help(&text)?;
    let has = |s: &str| switches.iter().any(|(n, _)| n == s);
    let mut supported = Vec::new();
    let mut unsupported = Vec::new();
    for (sw, takes, knob, _) in KNOWN {
        let listed = switches.iter().find(|(n, _)| n == sw);
        match listed {
            Some((_, t)) if t == takes => {
                supported.push(json!({"knob": knob, "switch": format!("--{sw}")}))
            }
            Some(_) => unsupported.push(
                json!({"knob": knob, "reason": "switch shape differs from adapter expectation"}),
            ),
            None => unsupported.push(json!({"knob": knob, "reason": "switch not listed in help"})),
        }
    }
    let ignored: Vec<String> = switches
        .iter()
        .filter(|(n, _)| !KNOWN.iter().any(|(k, ..)| k == n))
        .map(|(n, _)| format!("--{n}"))
        .collect();
    let bench_ev = if has("benchmark") {
        "switch listed; replay, camera and track not verified by a run"
    } else {
        "switch not listed"
    };
    Ok(json!({
        "game": "stk",
        "adapter_version": ADAPTER_VERSION,
        "evidence": if source == "offline-help-file" { "offline" } else { "probe" },
        "source": source,
        "game_build": version,
        "capabilities": {
            "discovery": cap(if exe.is_some() {"verified"}else{"unknown"}, source),
            "settings_readback": cap("unknown", "config file not read"),
            "isolated_launch": cap("unknown", "no launch performed"),
            "repeatable_benchmark": cap(if has("benchmark") { "unknown" } else { "unsupported" }, bench_ev),
            "timing_import": cap("verified", "PresentMon CSV import via ember import"),
            "asset_overlay": cap("unsupported", "not implemented in v0.1"),
            "renderer_integration": cap("unsupported", "not implemented in v0.1"),
            "rollback": cap("unknown", "no settings applied or restored"),
        },
        "supported": supported,
        "unsupported": unsupported,
        "ignored_switches": ignored,
    }))
}

/// Build a conservative dry-run plan from an analysis. Never writes or launches.
pub fn check_budget(target_fps: u32, budget_min: u32) -> Result<(), String> {
    if !(1..=240).contains(&target_fps) {
        return Err("--target-fps must be 1..=240".into());
    }
    if !(1..=480).contains(&budget_min) {
        return Err("--budget-min must be 1..=480".into());
    }
    Ok(())
}
pub fn plan(analysis: &Value, target_fps: u32, budget_min: u32) -> Result<Value, String> {
    check_budget(target_fps, budget_min)?;
    if analysis["game"] != "stk" {
        return Err("plan stk needs an stk analysis".into());
    }
    let listed = |knob: &str| {
        analysis["supported"]
            .as_array()
            .is_some_and(|a| a.iter().any(|s| s["knob"] == knob))
    };
    let common = json!({
        "game": "stk",
        "adapter_version": ADAPTER_VERSION,
        "dry_run": true,"evidence":analysis["evidence"],"isolated_launch":"unverified, use manual capture in an isolated profile","memory":"unknown","rollback":"discard isolated profile after verifying no user files were changed",
        "side_effects": "No benchmark or settings writes by Ember. An explicit --exe runs help and version probes.",
        "target_fps": target_fps,
        "budget_min": budget_min,
        "game_build": analysis["game_build"],
        "unsupported": analysis["unsupported"],
    });
    let mut out = common;
    if !listed("benchmark") {
        out["status"] = json!("manual");
        out["candidates"] = json!([]);
        out["steps"] = json!([
            "Benchmark switch unavailable or unverified: run a fixed scene manually with a fixed camera.",
            "Capture with PresentMon (MsBetweenPresents), select one PID and swap chain.",
            "Record build, settings, backend, power and resolution in a manifest.",
            "Import with `ember import` and compare with `ember compare`.",
        ]);
        return Ok(out);
    }
    let base = ["--benchmark"];
    let mut candidates: Vec<Value> = KNOWN
        .iter()
        .filter_map(|(_, _, knob, args)| args.filter(|_| listed(knob)).map(|a| (knob, a)))
        .map(|(knob, a)| {
            let args: Vec<&str> = base.iter().chain(a.iter()).copied().collect();
            json!({"knob": knob, "args": args, "changes": [knob]})
        })
        .collect();
    let fit = (budget_min / MINUTES_PER_RUN).saturating_sub(OVERHEAD_RUNS) as usize;
    let dropped = candidates.len().saturating_sub(fit);
    candidates.truncate(fit);
    out["control"] = json!({"args": base, "runs": 2, "purpose": "A/A noise floor"});
    out["minutes_per_run_ceiling"] = json!(MINUTES_PER_RUN);
    out["verification"] = json!([
        "Confirm the benchmark replays Black Forest with a fixed camera before trusting results.",
        "Read back effective settings after each run; discard runs where they differ from the plan.",
        "Recheck the best candidate against a fresh control before reporting improvement.",
        format!(
            "Success requires stable pacing at or above {target_fps} FPS, not average FPS alone."
        ),
    ]);
    if fit == 0 {
        out["status"] = json!("insufficient_budget");
        out["candidates"] = json!([]);
        out["required_min"] = json!(MINUTES_PER_RUN * (OVERHEAD_RUNS + 1));
    } else {
        let runs = OVERHEAD_RUNS + candidates.len() as u32;
        out["status"] = json!("planned");
        out["candidates"] = Value::Array(candidates);
        out["candidates_dropped_for_budget"] = json!(dropped);
        out["time_ceiling_min"] = json!(runs * MINUTES_PER_RUN);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stk-help.txt")
    }

    #[test]
    fn parses_fixture_strictly() {
        let s = parse_help(&std::fs::read_to_string(fixture()).unwrap()).unwrap();
        let names: Vec<_> = s.iter().map(|(n, t)| (n.as_str(), *t)).collect();
        assert_eq!(
            names,
            [
                ("benchmark", false),
                ("screensize", true),
                ("disable-ssao", false),
                ("shadows", true)
            ]
        );
    }

    #[test]
    fn rejects_junk_help() {
        assert_eq!(
            parse_help("  -s,  --screensize=WxH   Set the display size").unwrap(),
            [("screensize".into(), true)]
        );
        assert!(parse_help("no switches here\n--flush-left ignored\n").is_err());
        assert!(parse_help("  --ok\0").is_err());
        assert_eq!(
            parse_help("  --Bad\n  --x=\n  ---y\n  --good\n")
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn offline_analysis_cannot_launch() {
        let a = analyze(None, Some(&fixture())).unwrap();
        assert_eq!(a["source"], "offline-help-file");
        assert_eq!(a["evidence"], "offline");
        assert_eq!(
            a["capabilities"]["repeatable_benchmark"]["state"],
            "unknown"
        );
        assert!(
            a["unsupported"]
                .as_array()
                .unwrap()
                .iter()
                .any(|u| u["knob"] == "mlaa")
        );
    }

    #[test]
    fn needs_exactly_one_input() {
        assert!(analyze(None, None).is_err());
        let p = fixture();
        assert!(analyze(Some(&p), Some(&p)).is_err());
    }

    #[test]
    fn exe_checks() {
        assert!(
            check_exe(Path::new("supertuxkart.exe"))
                .unwrap_err()
                .contains("absolute")
        );
        let dir = std::env::temp_dir().join("ember stk spaces");
        let missing = dir.join("supertuxkart.exe");
        assert!(check_exe(&missing).unwrap_err().contains("not found"));
        // A real, trusted-looking path with the wrong name is never executed.
        assert!(check_exe(&fixture()).unwrap_err().contains("supertuxkart"));
        assert!(analyze(Some(&missing), None).is_err());
    }

    #[test]
    fn dry_run_plan_fits_budget() {
        let a = analyze(None, Some(&fixture())).unwrap();
        let p = plan(&a, 30, 15).unwrap();
        assert_eq!(p["status"], "planned");
        assert_eq!(p["dry_run"], true);
        let c = p["candidates"].as_array().unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0]["args"], json!(["--benchmark", "--screensize=960x540"]));
        assert_eq!(p["candidates_dropped_for_budget"], 1);
        assert_eq!(p["time_ceiling_min"], 15);
        assert_eq!(
            plan(&a, 30, 12).unwrap()["candidates"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let tight = plan(&a, 30, 10).unwrap();
        assert_eq!(tight["status"], "insufficient_budget");
        assert!(plan(&a, 0, 10).is_err());
        assert!(plan(&json!({"game": "other"}), 30, 10).is_err());
    }

    #[test]
    fn manual_fallback_without_benchmark() {
        let dir = std::env::temp_dir().join(format!("ember-stk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("help.txt");
        std::fs::write(&f, "  --shadows=n  x\n").unwrap();
        let a = analyze(None, Some(&f)).unwrap();
        let p = plan(&a, 30, 60).unwrap();
        assert_eq!(p["status"], "manual");
        assert_eq!(
            a["capabilities"]["repeatable_benchmark"]["state"],
            "unsupported"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(windows)]
    fn powershell() -> PathBuf {
        PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32/WindowsPowerShell/v1.0/powershell.exe")
    }

    #[cfg(windows)]
    #[test]
    fn probe_nonzero_timeout_and_bound() {
        let ps = powershell();
        let base = ["-NoProfile", "-NonInteractive", "-Command"];
        let run = |cmd: &str, t: u64, lim: u64| {
            let args: Vec<&str> = base.iter().copied().chain([cmd]).collect();
            probe(&ps, &args, Duration::from_millis(t), lim)
        };
        assert!(run("exit 3", 20000, 1024).unwrap_err().contains("exited"));
        assert!(
            run("Start-Sleep 30", 300, 1024)
                .unwrap_err()
                .contains("timed out")
        );
        assert!(
            run("'x'*5000", 20000, 100)
                .unwrap_err()
                .contains("exceeded")
        );
        assert_eq!(
            run("'  --benchmark'", 20000, 1024).unwrap().trim(),
            "--benchmark"
        );
    }
}
