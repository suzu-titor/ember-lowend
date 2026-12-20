use ember::{
    Manifest,
    adapters::stk,
    doctor,
    report::{self, Run},
    trace,
};
use serde_json::Value;
use std::{fs::File, path::Path, process::ExitCode};

const HELP: &str = r#"Ember | local frame pacing research
  ember doctor
  ember discover stk
  ember analyze stk (--help-file FILE | --exe TRUSTED_ABSOLUTE_PATH)
  ember plan stk (--help-file FILE | --exe TRUSTED_ABSOLUTE_PATH) --target-fps 30 --budget-min 18 --dry-run
  ember import --csv FILE --manifest FILE --out NEW_FILE
  ember compare BASELINE CANDIDATE
  ember stk-native --cpu CPU0.csv --report PERF.csv
  ember schedule --pairs 5 --seconds 90 --budget-min 60
  ember series DIRECTORY --pairs 5
  ember texture SCENERY.ppm NEW_PACK.json --opaque-srgb-scenery
  ember geometry GRID.json NEW_LOD.json
  ember motion BASE_DIR TEST_DIR --frames N --pose ID --test-pose ID
  ember visual BASE.ppm TEST.ppm --pose ID --test-pose ID
Append --json for machine-readable output."#;

fn take(args: &mut Vec<String>, key: &str) -> Option<String> {
    let i = args.iter().position(|s| s == key)?;
    if i + 1 == args.len() || args[i + 1].starts_with("--") {
        return None;
    }
    args.remove(i);
    Some(args.remove(i))
}
fn require(args: &mut Vec<String>, key: &str) -> Result<String, String> {
    take(args, key).ok_or_else(|| format!("missing {key} value"))
}
fn number(args: &mut Vec<String>, key: &str) -> Result<u32, String> {
    require(args, key)?
        .parse()
        .map_err(|_| format!("invalid number for {key}"))
}
fn flag(args: &mut Vec<String>, key: &str) -> bool {
    if let Some(i) = args.iter().position(|s| s == key) {
        args.remove(i);
        true
    } else {
        false
    }
}
fn finish(args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err("unexpected or duplicate argument, see --help".into())
    }
}
fn run(mut args: Vec<String>) -> Result<Value, String> {
    let command = args.remove(0);
    match command.as_str() {
        "stk-native" => {
            let cpu = require(&mut args, "--cpu")?;
            let report = require(&mut args, "--report")?;
            finish(&args)?;
            ember::native::read(Path::new(&cpu), Path::new(&report))
        }
        "doctor" => {
            finish(&args)?;
            Ok(doctor::report())
        }
        "discover" if args == ["stk"] => Ok(stk::discover()),
        "analyze" | "plan" if args.first().is_some_and(|s| s == "stk") => {
            args.remove(0);
            let exe = take(&mut args, "--exe");
            let help = take(&mut args, "--help-file");
            let plan = if command == "plan" {
                if !flag(&mut args, "--dry-run") {
                    return Err("plan requires --dry-run".into());
                }
                Some((
                    number(&mut args, "--target-fps")?,
                    number(&mut args, "--budget-min")?,
                ))
            } else {
                None
            };
            finish(&args)?;
            if let Some((fps, min)) = plan {
                stk::check_budget(fps, min)?;
            }
            let analysis = stk::analyze(
                exe.as_deref().map(Path::new),
                help.as_deref().map(Path::new),
            )?;
            if let Some((fps, min)) = plan {
                stk::plan(&analysis, fps, min)
            } else {
                Ok(analysis)
            }
        }
        "import" => {
            let csv = require(&mut args, "--csv")?;
            let manifest = require(&mut args, "--manifest")?;
            let out = require(&mut args, "--out")?;
            finish(&args)?;
            let manifest: Manifest = report::read(Path::new(&manifest), 65536)?;
            manifest.validate()?;
            let f = File::open(csv).map_err(|e| format!("open CSV: {e}"))?;
            if !f
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= 256 * 1024 * 1024)
            {
                return Err("expected regular CSV up to 256 MiB".into());
            }
            let trace = trace::parse(f, &manifest.capture)?;
            let r = Run { manifest, trace };
            let summary = r.summary()?;
            report::save(Path::new(&out), &r)?;
            Ok(summary)
        }
        "compare" if args.len() == 2 => report::compare(
            &Run::load(Path::new(&args[0]))?,
            &Run::load(Path::new(&args[1]))?,
        ),
        "geometry" if args.len() == 2 => {
            ember::geometry::convert(Path::new(&args[0]), Path::new(&args[1]))
        }
        "texture" => {
            if !flag(&mut args, "--opaque-srgb-scenery") || args.len() != 2 {
                return Err("requires two paths and --opaque-srgb-scenery".into());
            }
            ember::images::texture(Path::new(&args[0]), Path::new(&args[1]))
        }
        "visual" | "motion" => {
            let count = if command == "motion" {
                Some(number(&mut args, "--frames")?)
            } else {
                None
            };
            let pose = require(&mut args, "--pose")?;
            let test = require(&mut args, "--test-pose")?;
            if args.len() != 2 || pose.trim().is_empty() || pose != test {
                return Err("need two images and identical declared poses".into());
            }
            if let Some(n) = count {
                return ember::images::motion(Path::new(&args[0]), Path::new(&args[1]), n);
            }
            ember::images::visual(Path::new(&args[0]), Path::new(&args[1]))
        }
        "schedule" => {
            let pairs = number(&mut args, "--pairs")?;
            let seconds = number(&mut args, "--seconds")?;
            let budget = number(&mut args, "--budget-min")?;
            finish(&args)?;
            ember::series::schedule(pairs, seconds, budget)
        }
        "series" => {
            let pairs = number(&mut args, "--pairs")?;
            if args.len() != 1 {
                return Err("expected one run directory".into());
            }
            ember::series::analyze(Path::new(&args[0]), pairs)
        }
        _ => Err("unknown command or invalid arguments, see --help".into()),
    }
}
fn display(value: &Value, indent: usize, signed: bool) {
    match value {
        Value::Object(fields) => {
            for (key, val) in fields {
                print!("{:indent$}{}: ", "", key.replace('_', " "));
                if val.is_array() || val.is_object() {
                    println!();
                }
                display(
                    val,
                    indent + 2,
                    signed || key.starts_with("signed_") || key.ends_with("_pct"),
                );
            }
        }
        Value::Array(items) => {
            for item in items {
                print!("{:indent$}- ", "");
                if item.is_object() {
                    println!();
                }
                display(item, indent + 2, signed);
            }
        }
        Value::Number(n) if signed => println!("{:+.4}", n.as_f64().unwrap()),
        Value::Number(n) if n.is_f64() => println!("{:.4}", n.as_f64().unwrap()),
        Value::String(s) => println!("{}", s.escape_debug()),
        Value::Null => println!("n/a"),
        _ => println!("{value}"),
    }
}

fn main() -> ExitCode {
    let mut args: Vec<_> = match std::env::args_os()
        .skip(1)
        .map(|a| a.into_string())
        .collect::<Result<_, _>>()
    {
        Ok(args) => args,
        Err(_) => {
            eprintln!("ember: expected Unicode arguments");
            return ExitCode::FAILURE;
        }
    };
    let json = flag(&mut args, "--json");
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    match run(args) {
        Ok(v) => {
            if json {
                println!("{v}")
            } else {
                display(&v, 0, false)
            };
            ExitCode::SUCCESS
        }
        Err(e) => {
            if json {
                eprintln!("{}", serde_json::json!({"error":e}))
            } else {
                eprintln!("ember: {e}")
            };
            ExitCode::FAILURE
        }
    }
}
