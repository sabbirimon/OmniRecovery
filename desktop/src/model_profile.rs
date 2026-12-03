use serde_json::{Value, json};

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn host_memory() -> Option<u64> {
    use std::process::Command;
    #[cfg(target_os = "macos")]
    let result = Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()?;
    #[cfg(target_os = "windows")]
    let result = {
        use std::os::windows::process::CommandExt;
        let system = std::path::PathBuf::from(std::env::var_os("SystemRoot")?);
        Command::new(system.join("System32/WindowsPowerShell/v1.0/powershell.exe"))
            .args(["-NoProfile", "-NonInteractive", "-Command", "(Get-CimInstance -ClassName Win32_ComputerSystem -OperationTimeoutSec 3).TotalPhysicalMemory"])
            .creation_flags(0x08000000).output().ok()?
    };
    if !result.status.success() {
        return None;
    }
    std::str::from_utf8(&result.stdout)
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|n| *n > 0)
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn host_memory() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/meminfo").ok()?;
    status
        .lines()
        .find_map(|line| {
            line.strip_prefix("MemTotal:")?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })?
        .checked_mul(1024)
}

fn fit(memory: Option<u64>) -> Value {
    let gib = memory.map(|n| n / (1024 * 1024 * 1024));
    // Conservative planning profiles leave memory for the OS, recovery engine and context.
    let (model, download) = match gib {
        Some(24..) => ("qwen2.5:3b", "1.9 GB"),
        Some(12..) => ("qwen2.5:1.5b", "986 MB"),
        _ => ("qwen2.5:0.5b", "398 MB"),
    };
    json!({"ram_gib":gib,"model":model,"download":download,"arch":std::env::consts::ARCH})
}

#[tauri::command]
pub(super) async fn local_model_fit() -> Result<Value, String> {
    super::work(|| Ok(fit(host_memory()))).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_profiles_leave_headroom_and_support_unknown_hardware() {
        for (ram, name) in [
            (None, "qwen2.5:0.5b"),
            (Some(8), "qwen2.5:0.5b"),
            (Some(16), "qwen2.5:1.5b"),
            (Some(24), "qwen2.5:3b"),
        ] {
            assert_eq!(fit(ram.map(|n| n << 30))["model"], name);
        }
    }
}
