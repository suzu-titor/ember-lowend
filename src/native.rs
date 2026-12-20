//! SuperTuxKart 1.5 Profiler::writeToFile. Engine intervals are independent
//! of PresentMon and must never enter the presentation-cadence series.
use crate::metrics;
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
};

const GRAPHICS: &str = "Graphics parameters, Resolution width, Resolution height, Render resolution,Dynamic lighting, Particle effects, Animated characters, Geometry Detail, Bloom, Glow, Light Shaft, Anti-Aliasing (MLAA), SSAO,Anisotropic Filtering, Shadow Resolution, Light scattering, Degraded IBL,Motion Blur, Depth of Field, Texture compression, HD Textures, HQ Mipmap,";

fn fields(s: &str) -> Vec<&str> {
    s.trim_end_matches(',').split(',').map(str::trim).collect()
}

fn parse(cpu: impl BufRead, report: &str) -> Result<Value, String> {
    let mut summary = report.lines();
    if summary.next().map(fields) != Some(vec!["Total frame count", "Total profiling time (ms)"]) {
        return Err("expected STK 1.5 performance report".into());
    }
    let totals = fields(summary.next().unwrap_or_default());
    let heading = summary
        .find(|s| s.starts_with("Graphics parameters"))
        .unwrap_or_default();
    let names = fields(heading);
    let values = fields(summary.next().unwrap_or_default());
    if names != fields(GRAPHICS) || names.len() != values.len() || values[0] != "Values" {
        return Err("missing or incompatible STK graphics parameters".into());
    }
    let mut settings = serde_json::Map::new();
    for (name, value) in names.iter().zip(&values).skip(1) {
        let number = value
            .parse::<serde_json::Number>()
            .map_err(|_| format!("invalid {name}"))?;
        settings.insert(name.to_string(), Value::Number(number));
    }
    let mut lines = cpu.lines();
    let header = lines
        .next()
        .transpose()
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    if !header.starts_with("#  \"Main loop(1)\",") {
        return Err("expected STK 1.5 CPU thread 0 Main loop marker".into());
    }
    let columns = header.matches("\",").count();
    // Marker numbers vary between builds. Only summarize named, inclusive
    // CPU intervals. They overlap, and include blocking and preemption.
    let names = [
        "Update race",
        "IrrDriver update",
        "drawAll() for kart 0",
        "renderPlayerView() for kart 0",
        "World::update (Track object manager)",
    ];
    let mut children: Vec<_> = header
        .split('"')
        .skip(1)
        .step_by(2)
        .enumerate()
        .filter_map(|(index, label)| {
            let (name, _) = label.rsplit_once('(')?;
            names.contains(&name).then_some((index, name, 0u64, 0u32))
        })
        .collect();
    let mut us = 0u64;
    let mut times = Vec::new();
    let mut excluded = 0;
    for (i, line) in lines.enumerate() {
        let line = line.map_err(|e| e.to_string())?;
        let bad = || format!("invalid STK CPU marker row {}", i + 2);
        let row = line.trim_end().strip_suffix(',').ok_or_else(bad)?;
        if row.split(',').count() != columns {
            return Err(bad());
        }
        let mut t = 0;
        let mut selected = children.iter_mut().peekable();
        for (index, value) in row.split(',').enumerate() {
            let value = value.trim().parse::<u32>().map_err(|_| bad())?;
            if index == 0 {
                t = value;
            } else if t != 0 && selected.peek().is_some_and(|c| c.0 == index) {
                let (_, _, sum, max) = selected.next().unwrap();
                *sum += u64::from(value);
                *max = (*max).max(value);
            }
        }
        if i == 0 && t == 0 {
            excluded = 1;
            continue;
        }
        if t == 0 {
            return Err(bad());
        }
        // At capacity the circular buffer no longer proves full race coverage.
        if i >= 59_998 {
            return Err("possible STK profiler wrap".into());
        }
        us += u64::from(t);
        times.push(f64::from(t) / 1000.);
    }
    if totals != [times.len().to_string(), (us / 1000).to_string()] {
        return Err("STK frame count or elapsed milliseconds disagree with report".into());
    }
    let metrics = metrics::compute(&times, 30)?;
    let mut markers = serde_json::Map::new();
    for (_, name, sum, max) in children {
        markers.insert(
            name.into(),
            json!({
                "mean_ms": sum as f64 / 1000. / times.len() as f64,
                "max_ms": max as f64 / 1000.
            }),
        );
    }
    Ok(json!({
        "source": "stk-1.5-main-loop",
        "excluded_initial_zero": excluded,
        "graphics": settings,
        "inclusive_cpu_markers": markers,
        "metrics": metrics
    }))
}

pub fn read(cpu: &Path, report: &Path) -> Result<Value, String> {
    fn open(path: &Path, limit: u64) -> Result<impl Read, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let meta = file.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.len() > limit {
            return Err("invalid STK input size or type".into());
        }
        Ok(file.take(limit))
    }
    let mut data = String::new();
    open(report, 1024 * 1024)?
        .read_to_string(&mut data)
        .map_err(|e| e.to_string())?;
    parse(BufReader::new(open(cpu, 128 * 1024 * 1024)?), &data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inclusive_markers_follow_names_and_skip_initial_zero() {
        let report = format!(
            "Total frame count, Total profiling time (ms),\n2, 30,\n\n{GRAPHICS}\nValues, 1280, 720, 1,{}",
            " 0,".repeat(18)
        );
        let cpu = "#  \"Main loop(1)\", \"Other(2)\", \"drawAll() for kart 0(3)\",\n0,0,9000,\n10000,5,1000,\n20000,7,3000,\n";
        let run = parse(cpu.as_bytes(), &report).unwrap();
        assert_eq!(
            run["inclusive_cpu_markers"]["drawAll() for kart 0"],
            json!({"mean_ms":2.0,"max_ms":3.0})
        );
    }
    #[test]
    fn native_trace_requires_matching_totals_and_marker() {
        let report = format!(
            "Total frame count, Total profiling time (ms),\n2, 30,\n\n{GRAPHICS}\nValues, 1280, 720, 1,{}",
            " 0,".repeat(18)
        );
        let cpu = "#  \"Main loop(1)\",   \n0, \n10000, \n20999, \n";
        let run = parse(cpu.as_bytes(), &report).unwrap();
        assert_eq!(run["metrics"]["total_ms"], 30.999);
        assert_eq!(run["excluded_initial_zero"], 1);
        assert_eq!(run["graphics"]["Resolution width"], 1280);
        for invalid in ["10, ", "0, ", "-1, ", "NaN, ", "20999"] {
            assert!(parse(cpu.replace("20999, ", invalid).as_bytes(), &report).is_err());
        }
        assert!(parse(cpu.replace("Main loop", "Render").as_bytes(), &report).is_err());
        assert!(parse(cpu.as_bytes(), &report.replace("2, 30,", "3, 30,")).is_err());
        assert!(parse(cpu.as_bytes(), &report.replace("Bloom", "Other")).is_err());
        assert!(parse(cpu.as_bytes(), &report.replace("1280", "NaN")).is_err());
        let multi = "#  \"Main loop(1)\",   \"Other(2)\",   \r\n10000, 6, \r\n20999, 0, \r\n";
        assert_eq!(
            parse(multi.as_bytes(), &report).unwrap()["excluded_initial_zero"],
            0
        );
        for bad in ["x, ", "", "1, 1, "] {
            assert!(parse(multi.replace("6, ", bad).as_bytes(), &report).is_err());
        }
    }
}
