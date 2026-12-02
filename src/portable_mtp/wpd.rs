use super::*;
use serde::de::DeserializeOwned;
use std::{process::Command, time::Duration};

fn shell<T: DeserializeOwned>(
    action: &str,
    device: &str,
    item: &str,
    stage: Option<&Path>,
) -> io::Result<T> {
    if device.len() > 80 || item.len() > 8192 || !device.is_ascii() || !item.is_ascii() {
        return Err(invalid("invalid portable-device identifier"));
    }
    let script = include_str!("wpd.ps1");
    let root = std::env::var_os("SystemRoot")
        .ok_or_else(|| invalid("Windows system folder unavailable"))?;
    let mut cmd =
        Command::new(Path::new(&root).join("System32/WindowsPowerShell/v1.0/powershell.exe"));
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x08000000);
    cmd.args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Sta",
        "-Command",
        script,
    ])
    .env("OMNI_WPD_ACTION", action)
    .env("OMNI_WPD_DEVICE", device)
    .env("OMNI_WPD_ITEM", item);
    if let Some(path) = stage {
        cmd.env("OMNI_WPD_OUTPUT", path);
    }
    let bytes = crate::acquisition::run_adapter_bytes(
        &mut cmd,
        Duration::from_secs(if action == "export" { 1860 } else { 90 }),
        None,
        32 * 1024 * 1024,
    )?;
    let payload: serde_json::Value = serde_json::from_slice(&bytes)?;
    if let Some(err) = payload["error"].as_str() {
        return Err(io::Error::other(err.to_owned()));
    }
    serde_json::from_value(payload["result"].clone()).map_err(io::Error::other)
}

pub fn devices() -> io::Result<Vec<PortableDevice>> {
    shell("devices", "", "", None)
}
pub fn list(device: &str, id: &str) -> io::Result<Vec<PortableEntry>> {
    shell("list", device, id, None)
}
pub fn read(device: &str, id: &str, out: &mut File) -> io::Result<u64> {
    let scratch = tempfile::tempdir()?;
    let expected: u64 = shell("export", device, id, Some(scratch.path()))?;
    let mut files = std::fs::read_dir(scratch.path())?;
    let path = files
        .next()
        .ok_or_else(|| invalid("Windows did not deliver a file"))??
        .path();
    if files.next().is_some() {
        return Err(invalid("Windows delivered unexpected additional files"));
    }
    let mut source = crate::source::open_image(&path)?;
    if io::copy(&mut source, out)? != expected {
        return Err(invalid("incomplete Windows portable-device copy"));
    }
    Ok(expected)
}
