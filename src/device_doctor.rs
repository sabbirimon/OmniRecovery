use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;

use crate::acquisition::{adapter_command, helper_candidates, run_adapter};
use crate::{DetectedDevice, Transport, detect_devices};

#[derive(Debug, Serialize)]
pub struct HelperDiagnostic {
    pub name: &'static str,
    pub selected: Option<PathBuf>,
    pub alternatives: Vec<PathBuf>,
}

#[derive(Debug, Serialize)]
pub struct ConnectionCheck {
    pub code: &'static str,
    pub state: &'static str,
    pub explanation: String,
    pub next_step: &'static str,
}

#[derive(Debug, Serialize)]
pub struct DeviceDiagnosis {
    pub schema_version: u32,
    pub engine_version: &'static str,
    pub host: &'static str,
    pub helpers: Vec<HelperDiagnostic>,
    pub adb_version: Option<String>,
    pub devices: Vec<DetectedDevice>,
    pub checks: Vec<ConnectionCheck>,
    pub scope: &'static str,
}

impl DeviceDiagnosis {
    /// Safe default for a diagnostic export: omit paths, versions containing paths,
    /// free-form helper errors, device names and identifiers.
    pub fn redacted(&self) -> serde_json::Value {
        use serde_json::json;
        json!({
            "schema_version": self.schema_version,
            "engine_version": self.engine_version,
            "host": self.host,
            "redacted": true,
            "adb_runs": self.adb_version.is_some(),
            "helpers": self.helpers.iter().map(|helper| json!({
                "name": helper.name,
                "installed": helper.selected.is_some(),
                "alternative_installations": helper.alternatives.len(),
            })).collect::<Vec<_>>(),
            "device_count": self.devices.len(),
            "checks": self.checks.iter().map(|check| json!({
                "code": check.code, "state": check.state, "next_step": check.next_step,
            })).collect::<Vec<_>>(),
            "scope": self.scope,
        })
    }
}

/// Inspect installed helpers and the local ADB connection without collecting phone content.
/// ADB may start its ordinary local server while enumerating transports.
pub fn diagnose_devices() -> DeviceDiagnosis {
    let helpers: Vec<_> = [
        "adb",
        "scrcpy",
        "idevice_id",
        "ideviceinfo",
        "omnirecovery-afc",
        "idevicebackup2",
    ]
    .into_iter()
    .map(|name| {
        let mut paths = helper_candidates(name);
        HelperDiagnostic {
            name,
            selected: paths.next(),
            alternatives: paths.take(16).collect(),
        }
    })
    .collect();
    let mut checks = Vec::new();
    let adb = &helpers[0];
    let adb_version = adapter_command("adb")
        .and_then(|mut command| run_adapter(command.arg("version"), Duration::from_secs(5)))
        .ok()
        .map(|version| version.chars().take(2048).collect::<String>());
    if adb.selected.is_none() {
        checks.push(ConnectionCheck {
            code: "adb_missing", state: "action_required",
            explanation: "Android Platform-Tools could not be located.".into(),
            next_step: "Install Android Platform-Tools. On Windows, place platform-tools beside OmniRecovery.exe.",
        });
    } else if adb_version.is_none() {
        checks.push(ConnectionCheck {
            code: "adb_launch_failed", state: "action_required",
            explanation: "The selected ADB executable could not return its version.".into(),
            next_step: "Extract the complete official Platform-Tools package, including its DLLs, and check operating-system permissions.",
        });
    } else {
        checks.push(ConnectionCheck {
            code: "adb_available",
            state: "ready",
            explanation: "The selected ADB executable runs.".into(),
            next_step: "Review the phone connection and authorization below.",
        });
    }
    if !adb.alternatives.is_empty() {
        checks.push(ConnectionCheck {
            code: "multiple_adb_installations", state: "review",
            explanation: "Additional ADB executables were found in the helper search locations.".into(),
            next_step: "Use the reported selected executable when troubleshooting. Other Android software may share the local ADB server.",
        });
    }
    let devices = if adb_version.is_some() {
        match detect_devices(Transport::Android) {
            Ok(devices) => {
                connection_checks(&devices, &mut checks);
                devices
            }
            Err(error) => {
                checks.push(ConnectionCheck {
                    code: "adb_inventory_failed", state: "action_required",
                    explanation: error.to_string(),
                    next_step: "Check the selected Platform-Tools installation, local ADB server, and phone connection, then retry.",
                });
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };
    DeviceDiagnosis {
        schema_version: 1,
        engine_version: env!("CARGO_PKG_VERSION"),
        host: std::env::consts::OS,
        helpers,
        adb_version,
        devices,
        checks,
        scope: "Local helper and USB ADB diagnostics. USB enumeration, driver health, and iOS trust require their platform-specific checks.",
    }
}

fn connection_checks(devices: &[DetectedDevice], checks: &mut Vec<ConnectionCheck>) {
    if devices.is_empty() {
        checks.push(ConnectionCheck {
            code: "no_adb_usb_devices", state: "action_required",
            explanation: "ADB returned no USB phone transports.".into(),
            next_step: "Unlock the phone, check the data cable, enable USB debugging, and approve the phone prompt. Windows may need an OEM ADB driver. Linux may need Android USB udev rules.",
        });
    }
    for device in devices {
        let (state, next_step) = match device.state.as_str() {
            "device" => (
                "ready",
                "Select this phone in My devices to browse shared files, capture, or mirror.",
            ),
            "unauthorized" | "authorizing" => (
                "action_required",
                "Unlock this phone and approve the USB debugging fingerprint.",
            ),
            "offline" | "connecting" => (
                "action_required",
                "Check this phone's cable and reconnect it. Recheck active jobs before restarting any shared ADB server.",
            ),
            "permission_required" => (
                "action_required",
                "Check the OEM ADB driver on Windows or Android USB udev permissions on Linux.",
            ),
            _ => (
                "limited",
                "Use the operation appropriate to this phone's boot mode. Normal shared-file browsing needs Android to be running and authorized.",
            ),
        };
        checks.push(ConnectionCheck {
            code: "phone_connection",
            state,
            explanation: format!("{} — {}", device.id, device.state),
            next_step,
        });
    }
}
