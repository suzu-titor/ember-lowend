use crate::{Manifest, metrics, trace};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub manifest: Manifest,
    pub trace: trace::Trace,
}

fn label(s: &str) -> bool {
    s.trim() == s
        && !s.is_empty()
        && s.len() <= 128
        && !s.contains(['/', '\\', '@', ':'])
        && !s.chars().any(char::is_control)
}

impl Manifest {
    pub fn validate(&self) -> Result<(), String> {
        let c = &self.capture;
        if self.schema_version != 1
            || c.source != "presentmon-csv"
            || c.metric != "MsBetweenPresents"
        {
            return Err("expected schema_version 1, presentmon-csv and MsBetweenPresents".into());
        }
        if !matches!(self.evidence.as_str(), "synthetic" | "measured")
            || !(1..=1000).contains(&self.target_fps)
            || self.cap_fps == Some(0)
            || self.output_px.contains(&0)
            || self.internal_px.contains(&0)
            || c.pid == 0
            || c.swap_chain
                .strip_prefix("0x")
                .filter(|s| s.len() <= 16 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                .and_then(|s| u64::from_str_radix(s, 16).ok())
                .is_none_or(|v| v == 0)
        {
            return Err(
                "invalid evidence, target, dimensions, cap, PID or hexadecimal swap chain".into(),
            );
        }
        let fields = [
            &self.run_id,
            &self.game,
            &self.game_build,
            &self.adapter_version,
            &self.machine_class,
            &self.driver,
            &self.backend,
            &self.scene,
            &self.camera,
            &self.power,
            &self.profile,
            &c.version,
            &c.window,
        ];
        if fields.iter().any(|s| !label(s))
            || self.machine_id.as_ref().is_some_and(|s| !label(s))
            || self.effective_settings.iter().any(|(k, v)| {
                !label(k)
                    || matches!(k.as_str(), "output_px" | "internal_px")
                    || !(v.is_boolean() || v.is_number() || v.as_str().is_some_and(label))
            })
        {
            return Err(
                "use short anonymous labels and scalar settings without paths or contact details"
                    .into(),
            );
        }
        if self.evidence == "measured"
            && (self.machine_id.as_ref().is_none_or(|id| {
                !(8..=64).contains(&id.len())
                    || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    || matches!(
                        id.to_ascii_lowercase().as_str(),
                        "unknown" | "test-only" | "anonymous"
                    )
                    || id.to_ascii_lowercase().contains("fixture")
            }) || self.effective_settings.is_empty()
                || fields.iter().any(|s| {
                    s.to_lowercase().contains("fixture") || s.to_lowercase().contains("synthetic")
                }))
        {
            return Err(
                "measured runs need settings, an opaque machine_id (8-64 ASCII letters, digits or hyphens) and non-fixture labels".into(),
            );
        }
        if self.treatment_keys.iter().collect::<BTreeSet<_>>().len() != self.treatment_keys.len()
            || self.treatment_keys.iter().any(|k| {
                !self.effective_settings.contains_key(k)
                    && !matches!(k.as_str(), "output_px" | "internal_px")
            })
        {
            return Err(
                "declare unique treatment keys present in candidate settings or dimensions".into(),
            );
        }
        Ok(())
    }
}

pub fn read<T: serde::de::DeserializeOwned>(path: &Path, limit: u64) -> Result<T, String> {
    let f = File::open(path).map_err(|e| format!("open input: {e}"))?;
    if !f.metadata().is_ok_and(|m| m.is_file() && m.len() <= limit) {
        return Err(format!("expected regular file up to {limit} bytes"));
    }
    let mut bytes = Vec::new();
    f.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err("input too large".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| format!("invalid JSON: {e}"))
}

pub fn save(path: &Path, data: &impl Serialize) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let tmp = parent.join(format!(".ember-{}.tmp", std::process::id()));
    let mut f = File::create_new(&tmp).map_err(|e| format!("create staging file: {e}"))?;
    let result = (|| {
        let bytes = serde_json::to_vec(data).map_err(std::io::Error::other)?;
        if bytes.len() > 128 * 1024 * 1024 {
            return Err(std::io::Error::other("output exceeds 128 MiB"));
        }
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        fs::hard_link(&tmp, path)
    })();
    let _ = fs::remove_file(tmp);
    result.map_err(|e| {
        format!("cannot publish output (use a new path on a hard-link capable volume): {e}")
    })
}

impl Run {
    pub fn load(path: &Path) -> Result<Self, String> {
        let r: Self = read(path, 128 * 1024 * 1024)?;
        r.validate()?;
        Ok(r)
    }
    fn validate(&self) -> Result<(), String> {
        self.manifest.validate()?;
        let t = &self.trace;
        if t.fixture_application && self.manifest.evidence != "synthetic" {
            return Err("fixture application requires synthetic evidence".into());
        }
        if t.excluded > 1
            || t.selected_rows != t.intervals.len() + t.excluded
            || t.selected_rows.saturating_add(t.other_rows) > trace::MAX_ROWS
            || t.dropped.is_some_and(|n| n > t.selected_rows)
            || t.limitations != trace::limitations(t.excluded, t.dropped, t.other_rows)
        {
            return Err("inconsistent trace counts or limitations".into());
        }
        Ok(())
    }
    pub fn summary(&self) -> Result<Value, String> {
        self.validate()?;
        let m = metrics::compute(&self.trace.intervals, self.manifest.target_fps)?;
        Ok(
            json!({"run":self.manifest.run_id,"profile":self.manifest.profile,"evidence":self.manifest.evidence,
        "metric":"MsBetweenPresents (application presentation cadence, not displayed FPS)",
        "selected_rows":self.trace.selected_rows,"low_1_convention":"1000 / mean of slowest ceil(N / 100) intervals in ms","collector":self.manifest.capture.version,"target_fps":self.manifest.target_fps,"excluded":self.trace.excluded,
        "limitations":self.trace.limitations,"other_rows":self.trace.other_rows,"dropped":self.trace.dropped,"metrics":m}),
        )
    }
}

pub fn compare(a: &Run, b: &Run) -> Result<Value, String> {
    let (x, y) = (&a.manifest, &b.manifest);
    let mut errors = Vec::new();
    macro_rules! check { ($($key:ident),*)=>{$(if x.$key!=y.$key{errors.push(stringify!($key).to_owned());})*}; }
    check!(
        game,
        game_build,
        adapter_version,
        evidence,
        machine_class,
        machine_id,
        driver,
        backend,
        scene,
        camera,
        power,
        cap_fps,
        vsync,
        target_fps
    );
    if x.capture.version != y.capture.version || x.capture.window != y.capture.window {
        errors.push("capture version/window".into());
    }
    let mut changes = serde_json::Map::new();
    let mut change = |k: &str, old: Value, new: Value| {
        if old != new {
            if !y.treatment_keys.iter().any(|t| t == k) || old.is_null() || new.is_null() {
                errors.push(format!("undeclared or missing {k}"));
            }
            changes.insert(k.to_owned(), json!({"before":old,"after":new}));
        }
    };
    for k in x
        .effective_settings
        .keys()
        .chain(y.effective_settings.keys())
        .collect::<BTreeSet<_>>()
    {
        change(
            k,
            json!(x.effective_settings.get(k)),
            json!(y.effective_settings.get(k)),
        );
    }
    change("output_px", json!(x.output_px), json!(y.output_px));
    change("internal_px", json!(x.internal_px), json!(y.internal_px));
    for k in &y.treatment_keys {
        if !changes.contains_key(k) {
            errors.push(format!("treatment did not change {k}"));
        }
    }
    if !errors.is_empty() {
        return Err(format!("incompatible runs: {}", errors.join(", ")));
    }
    let (left, right) = (a.summary()?, b.summary()?);
    let mut delta = serde_json::Map::new();
    for (k, v) in left["metrics"].as_object().unwrap() {
        if let (Some(first), Some(second)) = (v.as_f64(), right["metrics"][k].as_f64()) {
            delta.insert(k.clone(), json!(second - first));
        }
    }
    let ratio =
        |k: &str| right["metrics"][k].as_f64().unwrap() / left["metrics"][k].as_f64().unwrap();
    Ok(json!({"baseline":left,"candidate":right,"changes":changes,
    "resolution_tradeoff":x.output_px!=y.output_px || x.internal_px!=y.internal_px,
    "signed_candidate_minus_baseline":delta,"fps_change_pct":100.0*(ratio("average_fps")-1.0),
    "p99_time_reduction_pct":100.0*(1.0-ratio("p99_ms")),
    "verdict":"descriptive only; a single pair cannot establish improvement"}))
}
