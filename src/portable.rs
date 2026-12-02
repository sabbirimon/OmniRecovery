//! User-accessible files exposed by an unlocked USB device.
use crate::source::invalid;
use serde::{Deserialize, Serialize};
use std::{io, path::Path};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum PortableTransport {
    Mtp,
    Ios,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PortableDevice {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PortableEntry {
    pub id: String,
    pub name: String,
    pub is_dir: bool,
    pub size: Option<u64>,
}

impl PortableTransport {
    pub fn devices(self) -> io::Result<Vec<PortableDevice>> {
        match self {
            Self::Mtp => crate::portable_mtp::devices(),
            Self::Ios => crate::portable_ios::devices(),
        }
    }

    pub fn list(self, device: &str, folder: &str) -> io::Result<Vec<PortableEntry>> {
        if device.is_empty() {
            return Err(invalid("select a connected device"));
        }
        let mut entries = match self {
            Self::Mtp => crate::portable_mtp::list(device, folder),
            Self::Ios => crate::portable_ios::list(device, folder),
        }?;
        entries.sort_by_cached_key(|entry| (!entry.is_dir, entry.name.to_lowercase()));
        Ok(entries)
    }

    pub fn save(
        self,
        device: &str,
        file: &str,
        target: &Path,
        expected_bytes: Option<u64>,
    ) -> io::Result<crate::ExportFile> {
        if device.is_empty() || file.is_empty() {
            return Err(invalid("select a file on a connected device"));
        }
        if target.try_exists()? {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "choose a new output filename",
            ));
        }
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let staging = tempfile::tempdir_in(parent)?;
        let payload = staging.path().join("payload");
        match self {
            Self::Mtp => crate::portable_mtp::export(device, file, &payload)?,
            Self::Ios => crate::portable_ios::export(device, file, &payload)?,
        }
        let receipt = crate::verify_file(&payload)?;
        if expected_bytes.is_some_and(|bytes| bytes != receipt.length) {
            return Err(invalid(
                "received file length differs from the device listing; refresh and retry",
            ));
        }
        std::fs::File::options()
            .write(true)
            .open(&payload)?
            .sync_all()?;
        tempfile::TempPath::try_from_path(payload)?
            .persist_noclobber(target)
            .map_err(|e| e.error)?;
        Ok(receipt)
    }
}
