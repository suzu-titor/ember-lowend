//! End-to-end tests of the offline CLI: `doctor`, `import` and
//! `compare`, each with `--json`. Expectations follow docs/NEXT_SESSION.md and
//! src/report.rs. Standard library plus crates already in Cargo.toml only.

use serde_json::{Value, json};
use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Out {
    ok: bool,
    out: String,
    err: String,
}

fn ember<S: AsRef<OsStr>>(args: &[S]) -> Out {
    let o = Command::new(env!("CARGO_BIN_EXE_ember"))
        .args(args)
        .output()
        .expect("run ember");
    Out {
        ok: o.status.success(),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}

/// Success: exit 0 and one JSON document on stdout.
fn success(o: &Out) -> Value {
    assert!(o.ok, "expected success, stderr: {}", o.err);
    serde_json::from_str(o.out.trim()).expect("stdout is JSON")
}

/// Failure: nonzero exit, nothing on stdout, `{"error": ...}` on stderr.
fn failure(o: &Out, needle: &str) {
    assert!(!o.ok, "expected failure, stdout: {}", o.out);
    assert!(o.out.trim().is_empty(), "stdout on failure: {}", o.out);
    let e: Value = serde_json::from_str(o.err.trim()).expect("stderr is JSON");
    let msg = e["error"].as_str().expect("error string");
    assert!(msg.contains(needle), "`{msg}` lacks `{needle}`");
}

fn approx(v: &Value, want: f64) {
    let got = v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"));
    assert!((got - want).abs() < 1e-9, "{got} != {want}");
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn fresh(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{name}"));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn s(p: &Path) -> &str {
    p.to_str().expect("UTF-8 path")
}

fn read_json(p: &Path) -> Value {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}

fn write_json(p: &Path, v: &Value) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, serde_json::to_vec(v).unwrap()).unwrap();
}

fn import(csv: &Path, manifest: &Path, out: &Path) -> Out {
    ember(&[
        "import",
        "--csv",
        s(csv),
        "--manifest",
        s(manifest),
        "--out",
        s(out),
        "--json",
    ])
}

fn compare(a: &Path, b: &Path) -> Out {
    ember(&["compare", s(a), s(b), "--json"])
}

/// Imports both fixtures into a fresh, not yet existing directory.
fn runs(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let dir = fresh(name);
    let (a, b) = (dir.join("runs/stock.json"), dir.join("runs/candidate.json"));
    success(&import(&fixture("stock.csv"), &fixture("stock.json"), &a));
    success(&import(
        &fixture("candidate.csv"),
        &fixture("candidate.json"),
        &b,
    ));
    (dir, a, b)
}

/// Copy of a saved run with `edit` applied to its JSON.
fn variant(dir: &Path, base: &Path, name: &str, edit: impl FnOnce(&mut Value)) -> PathBuf {
    let mut v = read_json(base);
    edit(&mut v);
    let p = dir.join(format!("{name}.json"));
    write_json(&p, &v);
    p
}

/// Sets (or inserts) the value at a JSON pointer whose parent object exists.
fn set(v: &mut Value, pointer: &str, new: Value) {
    let (parent, key) = pointer.rsplit_once('/').unwrap();
    let parent = v
        .pointer_mut(parent)
        .unwrap_or_else(|| panic!("no {pointer}"));
    parent
        .as_object_mut()
        .expect("object parent")
        .insert(key.to_owned(), new);
}

#[test]
fn doctor_reports_json_without_capturing() {
    let v = success(&ember(&["doctor", "--json"]));
    assert!(v["os"].is_string());
    assert_eq!(v["architecture"], std::env::consts::ARCH);
    assert!(
        v["capture"]
            .as_str()
            .unwrap()
            .contains("no capture started")
    );
    for k in ["memory_channels", "temperature"] {
        assert!(v[k].as_str().unwrap().starts_with("unknown"), "{k}");
    }
    failure(&ember(&["doctor", "extra", "--json"]), "");
}

#[test]
fn import_fixtures_into_fresh_directory() {
    let (_dir, stock, candidate) = runs("import");

    let v = success(&import(
        &fixture("stock.csv"),
        &fixture("stock.json"),
        &stock.with_extension("again"),
    ));
    assert_eq!(
        (v["run"].as_str(), v["evidence"].as_str()),
        (Some("fixture-stock"), Some("synthetic"))
    );
    let m = &v["metrics"];
    assert_eq!(m["intervals"], 100);
    approx(&m["total_ms"], 3070.0);
    approx(&m["average_fps"], 100_000.0 / 3070.0);
    assert!((m["average_fps"].as_f64().unwrap() - 32.5733).abs() < 5e-5);
    approx(&m["p99_ms"], 30.0);
    approx(&m["low_1_fps"], 10.0);
    approx(&m["worst_ms"], 100.0);
    assert!(
        m["warning"]
            .as_str()
            .unwrap()
            .contains("100 valid intervals")
    );
    assert_eq!(
        (
            v["excluded"].as_u64(),
            v["other_rows"].as_u64(),
            v["dropped"].as_u64()
        ),
        (Some(0), Some(0), Some(0))
    );

    let saved = read_json(&stock);
    assert_eq!(saved["manifest"]["run_id"], "fixture-stock");
    assert_eq!(saved["trace"]["selected_rows"], 100);
    assert_eq!(saved["trace"]["intervals"].as_array().unwrap().len(), 100);
    let c = read_json(&candidate);
    assert_eq!(c["manifest"]["capture"]["pid"], 43);
    assert_eq!(c["trace"]["intervals"][0], 29.0);

    // Only the requested files remain: no staging leftovers.
    let mut names: Vec<_> = fs::read_dir(stock.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["candidate.json", "stock.again", "stock.json"]);
}

#[test]
fn import_refuses_to_overwrite() {
    let (dir, stock, _) = runs("overwrite");
    let before = fs::read(&stock).unwrap();
    // Even a different, valid run must not replace an existing output.
    failure(
        &import(
            &fixture("candidate.csv"),
            &fixture("candidate.json"),
            &stock,
        ),
        "",
    );
    assert_eq!(fs::read(&stock).unwrap(), before);
    let leftovers = fs::read_dir(dir.join("runs")).unwrap().count();
    assert_eq!(leftovers, 2, "failed import left staging files");
}

#[test]
fn import_rejects_bad_inputs_and_creates_nothing() {
    let dir = fresh("bad-import");
    let base = read_json(&fixture("stock.json"));
    let cases: Vec<(&str, &str, Value, &str)> = vec![
        ("evidence", "/evidence", json!("guess"), "invalid evidence"),
        ("target", "/target_fps", json!(0), "invalid evidence"),
        (
            "zero-dim",
            "/output_px",
            json!([0, 720]),
            "invalid evidence",
        ),
        ("pid", "/capture/pid", json!(0), "invalid evidence"),
        (
            "chain",
            "/capture/swap_chain",
            json!("1"),
            "invalid evidence",
        ),
        ("schema", "/schema_version", json!(2), "schema_version"),
        ("email", "/run_id", json!("user@example.com"), "anonymous"),
        (
            "posix-path",
            "/scene",
            json!("/home/me/replay"),
            "anonymous",
        ),
        ("win-path", "/camera", json!("C:\\Users\\me"), "anonymous"),
        (
            "nested-setting",
            "/effective_settings",
            json!({"ssao": [1]}),
            "anonymous",
        ),
        (
            "measured-fixture",
            "/evidence",
            json!("measured"),
            "measured runs need",
        ),
        (
            "unknown-treatment",
            "/treatment_keys",
            json!(["nope"]),
            "treatment keys",
        ),
        ("other-pid", "/capture/pid", json!(99), ""), // no rows for this PID
    ];
    for (name, pointer, value, needle) in cases {
        let mut m = base.clone();
        set(&mut m, pointer, value);
        let path = dir.join(format!("{name}.manifest.json"));
        write_json(&path, &m);
        let out = dir.join(format!("{name}.run.json"));
        failure(&import(&fixture("stock.csv"), &path, &out), needle);
        assert!(!out.exists(), "{name}: output created");
    }
    let out = dir.join("missing.run.json");
    failure(
        &import(&dir.join("missing.csv"), &fixture("stock.json"), &out),
        "",
    );
    failure(
        &import(&fixture("stock.csv"), &dir.join("missing.json"), &out),
        "",
    );
    // A candidate trace under the stock manifest's PID selects no rows.
    failure(
        &import(&fixture("candidate.csv"), &fixture("stock.json"), &out),
        "",
    );
    assert!(!out.exists());
    failure(
        &ember(&["import", "--csv", s(&fixture("stock.csv")), "--json"]),
        "",
    );
}

#[test]
fn measured_run_needs_clean_labels() {
    let dir = fresh("measured");
    let mut m = read_json(&fixture("stock.json"));
    for (p, v) in [
        ("/evidence", "measured"),
        ("/machine_id", "local-opaque-1"),
        ("/run_id", "run-a"),
        ("/game_build", "1.5"),
        ("/driver", "drv-1"),
        ("/backend", "vulkan"),
        ("/scene", "replay-1"),
        ("/capture/version", "pm-2"),
        ("/capture/window", "replay-full"),
    ] {
        set(&mut m, p, json!(v));
    }
    let path = dir.join("measured.json");
    write_json(&path, &m);
    failure(
        &import(&fixture("stock.csv"), &path, &dir.join("fake.json")),
        "fixture",
    );
    let sample = dir.join("sample.csv");
    fs::write(
        &sample,
        "ProcessID,SwapChainAddress,MsBetweenPresents\n42,0x1,30\n",
    )
    .unwrap();
    let v = success(&import(&sample, &path, &dir.join("out.json")));
    assert_eq!(v["evidence"], "measured");
    // The same labels without a local machine id are not measured evidence.
    set(&mut m, "/machine_id", Value::Null);
    write_json(&path, &m);
    failure(
        &import(&fixture("stock.csv"), &path, &dir.join("out2.json")),
        "machine_id",
    );
}

#[test]
fn compare_reports_signed_arithmetic() {
    let (_dir, stock, candidate) = runs("compare");
    let v = success(&compare(&stock, &candidate));
    assert_eq!(v["baseline"]["run"], "fixture-stock");
    assert_eq!(v["candidate"]["run"], "fixture-candidate");
    assert_eq!(v["resolution_tradeoff"], false);
    assert_eq!(
        v["changes"],
        json!({"ssao": {"before": true, "after": false}})
    );
    let d = &v["signed_candidate_minus_baseline"];
    approx(&d["p99_ms"], -1.0);
    approx(&d["total_ms"], -99.0);
    approx(&d["average_fps"], 100_000.0 / 2971.0 - 100_000.0 / 3070.0);
    approx(&d["low_1_fps"], 0.0);
    approx(&d["worst_ms"], 0.0);
    approx(&v["fps_change_pct"], 100.0 * (3070.0 / 2971.0 - 1.0));
    approx(&v["p99_time_reduction_pct"], 100.0 / 30.0);
    assert!(v["verdict"].as_str().unwrap().contains("descriptive only"));
}

#[test]
fn compare_signs_follow_candidate_minus_baseline() {
    let (dir, stock, candidate) = runs("signs");
    let mut slow = vec![json!(31.0); 99];
    slow.push(json!(100.0));
    let slower = variant(&dir, &candidate, "slower", |v| {
        set(v, "/trace/intervals", Value::Array(slow))
    });
    let v = success(&compare(&stock, &slower));
    let d = &v["signed_candidate_minus_baseline"];
    approx(&d["p99_ms"], 1.0);
    approx(&d["total_ms"], 99.0);
    approx(&d["average_fps"], 100_000.0 / 3169.0 - 100_000.0 / 3070.0);
    assert!(d["average_fps"].as_f64().unwrap() < 0.0);
    approx(&v["fps_change_pct"], 100.0 * (3070.0 / 3169.0 - 1.0));
    approx(&v["p99_time_reduction_pct"], 100.0 * (1.0 - 31.0 / 30.0));
    assert!(v["p99_time_reduction_pct"].as_f64().unwrap() < 0.0);
}

#[test]
fn compare_rejects_incompatible_contexts() {
    let (dir, stock, candidate) = runs("context");
    let cases: &[(&str, Value, &str)] = &[
        ("/manifest/game", json!("other"), "game"),
        ("/manifest/game_build", json!("fixture-2"), "game_build"),
        ("/manifest/adapter_version", json!("0.2"), "adapter_version"),
        ("/manifest/machine_class", json!("other"), "machine_class"),
        ("/manifest/machine_id", json!("local-a"), "machine_id"),
        ("/manifest/driver", json!("other"), "driver"),
        ("/manifest/backend", json!("other"), "backend"),
        ("/manifest/scene", json!("other"), "scene"),
        ("/manifest/camera", json!("other"), "camera"),
        ("/manifest/power", json!("battery"), "power"),
        ("/manifest/cap_fps", json!(30), "cap_fps"),
        ("/manifest/vsync", json!(true), "vsync"),
        ("/manifest/target_fps", json!(60), "target_fps"),
        (
            "/manifest/capture/window",
            json!("other"),
            "capture version/window",
        ),
        (
            "/manifest/capture/version",
            json!("other"),
            "capture version/window",
        ),
        // Treatment declarations.
        (
            "/manifest/treatment_keys",
            json!([]),
            "undeclared or missing ssao",
        ),
        (
            "/manifest/effective_settings/ssao",
            json!(true),
            "treatment did not change ssao",
        ),
        (
            "/manifest/output_px",
            json!([1920, 1080]),
            "undeclared or missing output_px",
        ),
        (
            "/manifest/internal_px",
            json!([960, 540]),
            "undeclared or missing internal_px",
        ),
        // Corrupt saved runs are refused on load.
        ("/trace/dropped", json!(500), "inconsistent trace"),
        ("/trace/selected_rows", json!(101), "inconsistent trace"),
        ("/trace/excluded", json!(2), "inconsistent trace"),
        ("/manifest/target_fps", json!(0), "invalid evidence"),
    ];
    for (i, (pointer, value, needle)) in cases.iter().enumerate() {
        let bad = variant(&dir, &candidate, &format!("bad{i}"), |v| {
            set(v, pointer, value.clone())
        });
        let out = compare(&stock, &bad);
        failure(&out, needle);
        if i < 19 {
            assert!(
                out.err.contains("incompatible runs"),
                "{pointer}: {}",
                out.err
            );
        }
    }
    // Reversed order declares no treatment, so the ssao change is undeclared.
    failure(&compare(&candidate, &stock), "undeclared or missing ssao");
    // A setting added by the candidate has no baseline value.
    let added = variant(&dir, &candidate, "added", |v| {
        set(v, "/manifest/effective_settings/shadows", json!(1));
        set(v, "/manifest/treatment_keys", json!(["ssao", "shadows"]));
    });
    failure(&compare(&stock, &added), "undeclared or missing shadows");
    failure(&ember(&["compare", s(&stock), "--json"]), "");
    failure(&compare(&stock, &dir.join("missing.json")), "");
}

#[test]
fn compare_flags_declared_resolution_changes() {
    let (dir, stock, candidate) = runs("resolution");
    for (key, after) in [("internal_px", [960, 540]), ("output_px", [1920, 1080])] {
        let tradeoff = variant(&dir, &candidate, key, |v| {
            set(v, &format!("/manifest/{key}"), json!(after));
            set(v, "/manifest/treatment_keys", json!(["ssao", key]));
        });
        let v = success(&compare(&stock, &tradeoff));
        assert_eq!(v["resolution_tradeoff"], true, "{key}");
        assert_eq!(
            v["changes"][key],
            json!({"before": [1280, 720], "after": after})
        );
        assert_eq!(
            v["changes"]["ssao"],
            json!({"before": true, "after": false})
        );
        assert_eq!(v["changes"].as_object().unwrap().len(), 2);
    }
}

#[test]
fn paired_noise_and_resume() {
    let (dir, a, b) = runs("series");
    let analyze = || ember(&["series", s(&dir), "--pairs", "1", "--json"]);
    for name in ["aa-1-a", "aa-1-b", "ab-1-a"] {
        variant(&dir, &a, name, |v| v["manifest"]["run_id"] = json!(name));
    }
    failure(&analyze(), "ab-1-b");
    variant(&dir, &b, "ab-1-b", |v| {
        v["manifest"]["run_id"] = json!("aa-1-a")
    });
    failure(&analyze(), "duplicate");
    variant(&dir, &b, "ab-1-b", |_| {});
    let v = success(&analyze());
    approx(&v["aa_median_abs_fps_pct"], 0.);
    approx(&v["median_fps_change_pct"], 100. * (3070. / 2971. - 1.));
    assert_eq!(v["short_trace"], true);
    assert_eq!(v["wins"], 1);
}

#[test]
fn offline_lab() {
    let dir = fresh("images");
    fs::create_dir_all(&dir).unwrap();
    let (a, b, out) = (dir.join("a.ppm"), dir.join("b.ppm"), dir.join("pack.json"));
    fs::write(&a, b"P6\n2 1\n255\n\0\0\0\xff\xff\xff").unwrap();
    fs::write(&b, b"P6\n2 1\n255\n\0\0\0\0\0\0").unwrap();
    let texture = || ember(&["texture", s(&a), s(&out), "--opaque-srgb-scenery", "--json"]);
    success(&texture());
    assert_eq!(read_json(&out)[1][0], json!([1, 1, [188, 188, 188]]));
    failure(&texture(), "publish");
    let diff = |pose: &str| {
        ember(&[
            "visual",
            s(&a),
            s(&b),
            "--pose",
            "hud",
            "--test-pose",
            pose,
            "--json",
        ])
    };
    failure(&diff("elsewhere"), "poses");
    assert_eq!(
        success(&diff("hud"))["inclusive_bounds"],
        json!([1, 0, 1, 0])
    );
    let plan = success(&ember(&[
        "plan",
        "stk",
        "--help-file",
        s(&fixture("stk-help.txt")),
        "--target-fps",
        "30",
        "--budget-min",
        "18",
        "--dry-run",
        "--json",
    ]));
    assert_eq!(plan["evidence"], "offline");
    assert_eq!(plan["candidates"].as_array().unwrap().len(), 3);
}

#[test]
fn motion_flags_transient_and_rejects_incomplete_sequences() {
    let dir = fresh("motion");
    let a = dir.join("a");
    let b = dir.join("b");
    for folder in [&a, &b] {
        fs::create_dir_all(folder).unwrap();
        for name in ["0000.ppm", "0001.ppm", "0002.ppm"] {
            fs::write(folder.join(name), b"P6\n1 1\n255\n\0\0\0").unwrap();
        }
    }
    let run = || {
        ember(&[
            "motion",
            s(&a),
            s(&b),
            "--frames",
            "3",
            "--pose",
            "clip",
            "--test-pose",
            "clip",
            "--json",
        ])
    };
    assert_eq!(
        success(&run())["absolute_rgb_residual_changes"][0]["peak"],
        0
    );
    fs::write(b.join("0001.ppm"), b"P6\n1 1\n255\n\xff\xff\xff").unwrap();
    let v = success(&run());
    for i in 0..2 {
        assert_eq!(v["absolute_rgb_residual_changes"][i]["peak"], 255);
    }
    fs::remove_file(b.join("0002.ppm")).unwrap();
    failure(&run(), "0002.ppm");
}
