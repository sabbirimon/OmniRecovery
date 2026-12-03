use std::process::Command;

use omnirecovery::{Transport, detect_devices};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{App, AppHandle, Manager, State};

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
struct PhoneStart {
    transport: Transport,
    id: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub(super) struct ToolStart {
    view: &'static str,
    scan_source: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    phone: Option<PhoneStart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    phone_category: Option<&'static str>,
    #[serde(skip)]
    title: &'static str,
}

#[derive(Clone)]
pub(super) struct Startup(Option<ToolStart>);

impl Startup {
    pub(super) fn capture_scope(&self) -> Option<String> {
        let phone = self.0.as_ref()?.phone.as_ref()?;
        let transport = phone_transport(phone.transport).ok()?;
        let mut digest = Sha256::new();
        digest.update(transport);
        digest.update([0]);
        digest.update(&phone.id);
        Some(format!("{:x}", digest.finalize()))
    }

    pub(super) fn check_phone(&self, transport: Transport, id: &str) -> Result<(), &'static str> {
        if let Some(phone) = self.0.as_ref().and_then(|tool| tool.phone.as_ref())
            && (phone.transport != transport || phone.id != id)
        {
            return Err("This workspace is assigned to a different phone.");
        }
        Ok(())
    }
}

fn tool(view: &str, source: Option<&str>) -> Result<ToolStart, &'static str> {
    let (view, title) = match view {
        "my-devices" => ("my-devices", "My devices"),
        "device-doctor" => ("device-doctor", "Device Doctor"),
        "devices" => ("devices", "Devices & storage"),
        "scan" => ("scan", "Scan media"),
        "capture" => ("capture", "Capture & clone"),
        "compare" => ("compare", "Compare captures"),
        "records-review" => ("records-review", "Chats & records"),
        "repair" => ("repair", "Repair files"),
        "transfer" => ("transfer", "Phone clone"),
        "service" => ("service", "Device service"),
        "mirror" => ("mirror", "Screen mirror"),
        "forensics" => ("forensics", "Forensics"),
        "security" => ("security", "Security scan"),
        "logs" => ("logs", "Scan logs"),
        "sanitize" => ("sanitize", "Sanitize plan"),
        "automation" => ("automation", "Automation"),
        _ => return Err("Unknown OmniRecovery tool."),
    };
    let scan_source = match (view, source) {
        (_, None) => None,
        ("scan", Some("android_export")) => Some("android_export"),
        ("scan", Some("ios_export")) => Some("ios_export"),
        ("mirror", Some("android")) => Some("android"),
        ("mirror", Some("android_wireless")) => Some("android_wireless"),
        _ => return Err("The selected tool does not support that initial source."),
    };
    Ok(ToolStart {
        view,
        scan_source,
        phone: None,
        phone_category: None,
        title,
    })
}

fn phone_transport(transport: Transport) -> Result<&'static str, &'static str> {
    match transport {
        Transport::Android => Ok("android"),
        Transport::AndroidWireless => Ok("android_wireless"),
        Transport::Ios => Ok("ios"),
        Transport::Camera => Err("Choose an Android, iPhone or iPad workspace."),
    }
}

fn phone_tool(transport: Transport, id: String) -> Result<ToolStart, &'static str> {
    phone_transport(transport)?;
    if id.is_empty()
        || id.len() > 128
        || !id.as_bytes()[0].is_ascii_alphanumeric()
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
    {
        return Err("Choose a connected phone from the device list.");
    }
    Ok(ToolStart {
        view: "my-devices",
        scan_source: None,
        phone: Some(PhoneStart { transport, id }),
        phone_category: None,
        title: "Phone workspace",
    })
}

fn phone_start(
    transport: Transport,
    id: String,
    category: Option<&str>,
) -> Result<ToolStart, &'static str> {
    let mut target = phone_tool(transport, id)?;
    if let Some(category) = category {
        if category == "live-screen" {
            target.phone_category = Some("live-screen");
            target.view = "live-screen";
            target.title = "Live screen";
            return Ok(target);
        }
        if transport == Transport::Ios {
            return Err("Choose an Android phone for live file browsing.");
        }
        if category == "mirror" {
            target.phone_category = Some("mirror");
            target.view = "mirror";
            target.title = "Screen mirror";
            return Ok(target);
        }
        target.phone_category = Some(match category {
            "files" => "files",
            "photos" => "photos",
            "videos" => "videos",
            "music" => "music",
            "documents" => "documents",
            "downloads" => "downloads",
            "trash" => "trash",
            "hidden" => "hidden",
            "encrypted" => "encrypted",
            "thumbnails" => "thumbnails",
            "cache_remnants" => "cache_remnants",
            _ => return Err("Unknown phone file category."),
        });
        target.view = "phone-files";
        target.title = "Phone file manager";
    }
    Ok(target)
}

pub(super) fn startup() -> Startup {
    let mut args = std::env::args().skip(1);
    let target = match args.next().as_deref() {
        Some("--tool-window") => args
            .next()
            .and_then(|view| tool(&view, args.next().as_deref()).ok()),
        Some("--phone-window") => {
            let transport = match args.next().as_deref() {
                Some("android") => Some(Transport::Android),
                Some("android_wireless") => Some(Transport::AndroidWireless),
                Some("ios") => Some(Transport::Ios),
                _ => None,
            };
            transport
                .zip(args.next())
                .and_then(|(transport, id)| phone_start(transport, id, args.next().as_deref()).ok())
        }
        _ => None,
    };
    Startup(target)
}

pub(super) fn set_title(app: &App, startup: &Startup) -> tauri::Result<()> {
    if let Some(start) = &startup.0
        && let Some(window) = app.get_webview_window("main")
    {
        window.set_title(&format!("OmniRecovery — {}", start.title))?;
    }
    Ok(())
}

#[tauri::command]
pub(super) fn tool_startup(startup: State<'_, Startup>) -> Option<ToolStart> {
    startup.0.clone()
}

pub(super) fn window_slot(app: &AppHandle, name: &str) -> Result<Option<std::fs::File>, String> {
    let dir = app.path().app_local_data_dir().map_err(super::error)?;
    std::fs::create_dir_all(&dir).map_err(super::error)?;
    lock_slot(&dir.join(name))
}

fn lock_slot(path: &std::path::Path) -> Result<Option<std::fs::File>, String> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(super::error)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(err) => Err(super::error(err)),
    }
}

fn spawn_window(app: &AppHandle, arguments: &[&str]) -> Result<bool, String> {
    let Some(slot) = window_slot(app, "detached-workspace.lock")? else {
        return Ok(false);
    };
    let executable = std::env::current_exe().map_err(super::error)?;
    // Each tool keeps its own selections and running jobs, even after the Toolbox closes.
    let mut command = Command::new(executable);
    #[cfg(target_os = "macos")]
    {
        let routes = omnirecovery::android_usb::private_usb_routes();
        if !routes.is_empty() {
            command.env(
                "OMNIRECOVERY_PARENT_USB_ROUTES",
                serde_json::to_string(&routes).map_err(super::error)?,
            );
        }
    }
    let mut child = command.args(arguments).spawn().map_err(super::error)?;
    std::thread::spawn(move || {
        let _ = child.wait();
        drop(slot);
    });
    Ok(true)
}

#[tauri::command]
pub(super) fn open_tool_window(
    app: AppHandle,
    startup: State<'_, Startup>,
    view: String,
    scan_source: Option<String>,
) -> Result<bool, String> {
    if startup.0.is_some() {
        return Ok(false);
    }
    let target = tool(&view, scan_source.as_deref())?;
    let mut arguments = vec!["--tool-window", target.view];
    arguments.extend(target.scan_source);
    spawn_window(&app, &arguments)
}

#[tauri::command]
pub(super) async fn open_phone_window(
    app: AppHandle,
    startup: State<'_, Startup>,
    transport: Transport,
    id: String,
    category: Option<String>,
) -> Result<(), String> {
    if startup.0.is_some() {
        return Err("Use the current phone workspace.".into());
    }
    let target = phone_start(transport, id, category.as_deref())?;
    let phone = target.phone.ok_or("Choose a phone.")?;
    super::work(move || {
        let expected = if phone.transport == Transport::Ios {
            "attached"
        } else {
            "device"
        };
        let count = detect_devices(phone.transport)
            .map_err(super::error)?
            .into_iter()
            .filter(|device| device.id == phone.id && device.state == expected)
            .count();
        if count != 1 {
            return Err("Reconnect the selected phone and approve its connection.".into());
        }
        let mut arguments = vec![
            "--phone-window",
            phone_transport(phone.transport)?,
            &phone.id,
        ];
        arguments.extend(target.phone_category);
        if spawn_window(&app, &arguments)? { Ok(()) } else { Err("A detached workspace is already open. Use the current window or close the detached workspace.".into()) }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_lease_per_window_kind_and_reusable_after_close() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("window.lock");
        let first = lock_slot(&path).unwrap().unwrap();
        assert!(lock_slot(&path).unwrap().is_none());
        drop(first);
        assert!(lock_slot(&path).unwrap().is_some());
    }

    #[test]
    fn opens_only_known_local_views_and_supported_source_hints() {
        assert_eq!(
            tool("scan", Some("ios_export")).unwrap().scan_source,
            Some("ios_export")
        );
        assert_eq!(tool("repair", None).unwrap().title, "Repair files");
        assert!(tool("https://example.invalid", None).is_err());
        assert!(tool("repair", Some("ios_export")).is_err());
        assert!(tool("scan", Some("../image.dd")).is_err());
    }

    #[test]
    fn phone_workspace_rejects_other_targets_and_accepts_wireless_ids() {
        let target = phone_tool(Transport::AndroidWireless, "192.168.1.5:45454".into()).unwrap();
        let startup = Startup(Some(target));
        assert!(
            startup
                .check_phone(Transport::AndroidWireless, "192.168.1.5:45454")
                .is_ok()
        );
        assert!(
            startup
                .check_phone(Transport::AndroidWireless, "192.168.1.6:45454")
                .is_err()
        );
        assert!(
            startup
                .check_phone(Transport::Android, "192.168.1.5:45454")
                .is_err()
        );
        assert!(phone_tool(Transport::Android, "../path".into()).is_err());
        assert!(phone_tool(Transport::Camera, "camera".into()).is_err());
        let other = Startup(Some(
            phone_tool(Transport::Android, "SECOND-PHONE".into()).unwrap(),
        ));
        assert_ne!(startup.capture_scope(), other.capture_scope());
        assert_eq!(Startup(None).capture_scope(), None);
    }

    #[test]
    fn file_manager_starts_for_the_selected_android_category() {
        let target = phone_start(Transport::Android, "PHONE-A".into(), Some("photos")).unwrap();
        assert_eq!(target.view, "phone-files");
        assert_eq!(target.phone_category, Some("photos"));
        assert!(phone_start(Transport::Android, "PHONE-A".into(), Some("../media")).is_err());
        assert!(phone_start(Transport::Ios, "PHONE-A".into(), Some("files")).is_err());
    }
}
