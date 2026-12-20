use serde_json::{Value, json};

pub fn report() -> Value {
    let mut info = platform();
    info["capture"] = json!(
        "Offline PresentMon legacy CSV import. Live collector availability unknown, no capture started."
    );
    info["memory_channels"] = json!("unknown: topology not measured");
    info["temperature"] = json!("unknown: sensors not queried");
    info["architecture"] = json!(std::env::consts::ARCH);
    info
}

#[cfg(windows)]
fn platform() -> Value {
    use std::{
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    let mut info = json!({"os":"Windows","logical_processors":std::thread::available_parallelism().ok().map(usize::from)});
    let query = r#"
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$o=Get-CimInstance Win32_OperatingSystem
$c=Get-CimInstance Win32_Processor
$m=Get-CimInstance Win32_ComputerSystem
$g=Get-CimInstance Win32_VideoController
$d=Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3'
@{os_version=$o.Version;cpu=@($c.Name);logical_processors=$m.NumberOfLogicalProcessors;ram_bytes=$m.TotalPhysicalMemory;available_ram_bytes=($o.FreePhysicalMemory*1024L);gpu=@($g|ForEach-Object {@{model=$_.Name;driver=$_.DriverVersion}});fixed_disks_free_bytes=@($d.FreeSpace)}|ConvertTo-Json -Compress
"#;
    let mut reason = "unknown: Windows CIM query unavailable";
    if let Some(root) = std::env::var_os("SystemRoot") {
        let shell =
            std::path::PathBuf::from(root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        if let Ok(mut child) = Command::new(shell)
            .args(["-NoProfile", "-NonInteractive", "-Command", query])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
        {
            let start = Instant::now();
            loop {
                match child.try_wait() {
                    Ok(Some(status)) if status.success() => {
                        if let Ok(Value::Object(fields)) =
                            serde_json::from_reader(child.stdout.take().unwrap())
                        {
                            for (key, val) in fields {
                                if !val.is_null()
                                    && val != json!([])
                                    && val != json!([null])
                                    && val != json!(0)
                                {
                                    info[key] = val;
                                }
                            }
                        }
                        break;
                    }
                    Ok(None) if start.elapsed() < Duration::from_secs(12) => {
                        std::thread::sleep(Duration::from_millis(20))
                    }
                    _ => {
                        let _ = child.kill();
                        let _ = child.wait();
                        reason = "unknown: Windows CIM failed or timed out";
                        break;
                    }
                }
            }
        }
    }
    for key in [
        "os_version",
        "logical_processors",
        "cpu",
        "gpu",
        "ram_bytes",
        "available_ram_bytes",
        "fixed_disks_free_bytes",
    ] {
        if info[key].is_null() {
            info[key] = json!(reason);
        }
    }
    info
}

#[cfg(not(windows))]
fn platform() -> Value {
    fn field(path: &str, name: &str) -> Option<String> {
        std::fs::read_to_string(path)
            .ok()?
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(k, _)| k.trim() == name)
            .map(|(_, v)| v.trim().to_string())
    }
    json!({"os":std::env::consts::OS,
        "cpu":field("/proc/cpuinfo","model name").unwrap_or_else(||"unknown: no procfs model".into()),
        "logical_processors_available":std::thread::available_parallelism().map(|n|n.to_string()).unwrap_or_else(|_|"unknown: unavailable".into()),
        "ram":field("/proc/meminfo","MemTotal").unwrap_or_else(||"unknown: no procfs memory".into()),
        "gpu":"unknown: GPU and driver discovery currently Windows only"})
}
