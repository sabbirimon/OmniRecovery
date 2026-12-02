//! Read-only access to files exposed by a phone in USB File Transfer mode.
use crate::source::invalid;
use crate::{PortableDevice, PortableEntry};
use std::{fs::File, io, path::Path};

#[cfg(target_os = "linux")]
mod gvfs;
#[cfg(unix)]
mod libmtp;
#[cfg(windows)]
mod wpd;

pub fn devices() -> io::Result<Vec<PortableDevice>> {
    #[cfg(windows)]
    return wpd::devices();
    #[cfg(unix)]
    {
        #[cfg(target_os = "linux")]
        {
            let mounted = gvfs::devices()?;
            if !mounted.is_empty() {
                // GVfs owns the active MTP session on these phones. Do not claim it again.
                return Ok(mounted);
            }
        }
        libmtp::devices()
    }
}

pub fn list(device: &str, folder: &str) -> io::Result<Vec<PortableEntry>> {
    #[cfg(windows)]
    let mut entries = wpd::list(device, folder)?;
    #[cfg(target_os = "macos")]
    let mut entries = libmtp::list(device, folder)?;
    #[cfg(target_os = "linux")]
    let mut entries = if device.starts_with("gvfs-") {
        gvfs::list(device, folder)?
    } else {
        libmtp::list(device, folder)?
    };
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then(a.id.cmp(&b.id))
    });
    Ok(entries)
}

pub fn export(device: &str, file: &str, destination: &Path) -> io::Result<()> {
    if file.is_empty() || destination.exists() {
        return Err(invalid("select a file and a new destination"));
    }
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    let length = read(device, file, temp.as_file_mut())?;
    if temp.as_file().metadata()?.len() != length {
        return Err(invalid(
            "received file size differs from the phone's report",
        ));
    }
    temp.as_file().sync_all()?;
    temp.persist_noclobber(destination).map_err(|e| e.error)?;
    Ok(())
}

fn read(device: &str, id: &str, out: &mut File) -> io::Result<u64> {
    #[cfg(windows)]
    return wpd::read(device, id, out);
    #[cfg(target_os = "linux")]
    if device.starts_with("gvfs-") {
        return gvfs::read(device, id, out);
    }
    #[cfg(unix)]
    libmtp::read(device, id, out)
}
