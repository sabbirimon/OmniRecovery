//! Shared iPhone and iPad media exposed by the standard, paired AFC service.
use crate::acquisition::{adapter_command, run_adapter_bytes, usb_serial};
use crate::{PortableDevice, PortableEntry};
use serde::Deserialize;
use std::{ffi::OsStr, io, path::Path, time::Duration};

#[derive(Deserialize)]
#[serde(untagged)]
enum Reply<T> {
    Failure { error: String },
    Success(T),
}

fn request<T: serde::de::DeserializeOwned>(args: &[&OsStr], timeout: Duration) -> io::Result<T> {
    let mut cmd = adapter_command("omnirecovery-afc").map_err(|_| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "The Apple media helper is missing. Install the complete OmniRecovery package.",
        )
    })?;
    let raw = run_adapter_bytes(
        cmd.arg("--json").args(args),
        timeout,
        None,
        32 * 1024 * 1024,
    )?;
    match serde_json::from_slice(&raw)? {
        Reply::Success(value) => Ok(value),
        Reply::Failure { error } => Err(io::Error::other(error)),
    }
}

pub fn devices() -> io::Result<Vec<PortableDevice>> {
    request(&[OsStr::new("devices")], Duration::from_secs(30))
}

fn media_path<'a>(device: &str, path: &'a str, root: bool) -> io::Result<&'a str> {
    if !usb_serial(device) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose a connected iOS device",
        ));
    }
    if root && (path.is_empty() || path == "/") {
        return Ok("/");
    }
    if path.len() > 4096
        || !path.starts_with('/')
        || path.as_bytes().contains(&0)
        || path[1..].split('/').any(|s| matches!(s, "" | "." | ".."))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose a file or folder under iOS shared media",
        ));
    }
    Ok(path)
}

pub fn list(device: &str, folder: &str) -> io::Result<Vec<PortableEntry>> {
    let folder = media_path(device, folder, true)?;
    request(
        &["list".as_ref(), device.as_ref(), folder.as_ref()],
        Duration::from_secs(300),
    )
}

pub fn export(device: &str, file: &str, destination: &Path) -> io::Result<()> {
    let file = media_path(device, file, false)?;
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let staging = tempfile::tempdir_in(parent)?;
    let payload = staging.path().join("payload");
    let expected: u64 = request(
        &[
            "export".as_ref(),
            device.as_ref(),
            file.as_ref(),
            payload.as_os_str(),
        ],
        Duration::from_secs(6 * 60 * 60),
    )?;
    let metadata = payload.symlink_metadata()?;
    if !metadata.is_file() || metadata.len() != expected {
        return Err(io::Error::other(
            "Apple media export did not match the reported file size",
        ));
    }
    tempfile::TempPath::try_from_path(payload)?
        .persist_noclobber(destination)
        .map_err(|e| e.error)?;
    Ok(())
}

pub fn create_folder(device: &str, parent: &str, name: &str) -> io::Result<PortableEntry> {
    let parent = media_path(device, parent, true)?;
    if name.is_empty()
        || matches!(name, "." | "..")
        || name.len() > 255
        || name.contains(['/', '\0'])
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Enter a single folder name",
        ));
    }
    request(
        &[
            "mkdir".as_ref(),
            device.as_ref(),
            parent.as_ref(),
            name.as_ref(),
        ],
        Duration::from_secs(30),
    )
}

pub fn import_file(device: &str, parent: &str, source: &Path) -> io::Result<PortableEntry> {
    let parent = media_path(device, parent, true)?;
    if !source.symlink_metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose a regular local file",
        ));
    }
    request(
        &[
            "import".as_ref(),
            device.as_ref(),
            parent.as_ref(),
            source.as_os_str(),
        ],
        Duration::from_secs(6 * 60 * 60),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits_sources_to_selected_usb_media() {
        assert_eq!(media_path("usb-1", "", true).unwrap(), "/");
        assert_eq!(
            media_path("usb-1", "/DCIM/holiday 📷.heic", false).unwrap(),
            "/DCIM/holiday 📷.heic"
        );
        for bad in [
            "/", "", "relative", "/../a", "/a//b", "/a/../b", "/a\0b", "/a/",
        ] {
            assert!(media_path("usb-1", bad, false).is_err());
        }
        assert!(media_path("--other-device", "/DCIM", true).is_err());
    }
}
