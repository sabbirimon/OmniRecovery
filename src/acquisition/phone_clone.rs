use super::*;
use std::collections::BTreeMap;

#[derive(Debug, Serialize)]
pub struct CloneCoverage {
    pub level: &'static str,
    pub transport: &'static str,
    pub status: &'static str,
    pub excluded: &'static [&'static str],
    pub issues: Vec<String>,
    pub source_hashes: Option<SourceHashes>,
}

#[derive(Debug, Default, Serialize)]
pub struct SourceHashes {
    pub matched: usize,
    pub mismatched: usize,
    pub source_only: usize,
    pub saved_only: usize,
    pub unreadable: usize,
    pub enumeration_finished: bool,
    pub examples: Vec<String>,
}

// The remote script is constant. File names are positional arguments and never evaluated as code.
// A NUL-delimited protocol preserves spaces and line breaks. 'end-0' distinguishes a complete
// traversal from an interrupted/permission-limited enumeration.
const SOURCE_HASH_SCRIPT: &str = r#"cd /sdcard || exit 1
command -v sha256sum >/dev/null || exit 1
find . -type f -exec sh -c 'for f do if h=$(sha256sum < "$f" 2>/dev/null); then printf "%s\000%s\000" "${h%% *}" "$f"; else printf "?\000%s\000" "$f"; fi; done' sh {} + 2>/dev/null
printf "end-%s\000" "$?""#;

impl SourceHashes {
    fn example(&mut self, kind: &str, path: &str) {
        if self.examples.len() < 32 {
            self.examples.push(format!("{kind}: {path}"));
        }
    }

    fn all_match(&self) -> bool {
        self.enumeration_finished
            && self.mismatched + self.source_only + self.saved_only + self.unreadable == 0
    }
}

fn compare_source(bytes: &[u8], saved: &ExportInventory) -> io::Result<SourceHashes> {
    let frames = bytes
        .strip_suffix(&[0])
        .ok_or_else(|| invalid("incomplete device hash response"))?;
    let mut parts: Vec<_> = frames.split(|&b| b == 0).collect();
    let end = parts
        .pop()
        .ok_or_else(|| invalid("missing device hash status"))?;
    if !end.starts_with(b"end-") || !parts.len().is_multiple_of(2) || parts.len() > 200_000 {
        return Err(invalid("invalid device hash inventory"));
    }
    let mut source = BTreeMap::new();
    for entry in parts.as_chunks::<2>().0 {
        let hash =
            std::str::from_utf8(entry[0]).map_err(|_| invalid("non-UTF-8 device hash record"))?;
        let path = std::str::from_utf8(entry[1])
            .map_err(|_| invalid("non-UTF-8 device hash record"))?
            .strip_prefix("./")
            .filter(|p| {
                !p.is_empty()
                    && p.len() <= 4096
                    && !p.split('/').any(|s| matches!(s, "" | "." | ".."))
            })
            .ok_or_else(|| invalid("invalid relative path in device hash inventory"))?;
        if !(hash == "?" || hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            || source.insert(path, hash).is_some()
        {
            return Err(invalid("invalid or duplicate device hash"));
        }
    }
    let mut counts = SourceHashes {
        enumeration_finished: end == b"end-0",
        ..Default::default()
    };
    for (path, hash) in &source {
        let saved_file = saved.files.get(&format!("shared-storage/{path}"));
        if *hash == "?" {
            counts.unreadable += 1;
            counts.example("source unreadable", path);
        } else if let Some(file) = saved_file {
            if hash.eq_ignore_ascii_case(&file.sha256) {
                counts.matched += 1;
            } else {
                counts.mismatched += 1;
                counts.example("source hash differs", path);
            }
        } else {
            counts.source_only += 1;
            counts.example("missing from copy", path);
        }
    }
    for path in saved
        .files
        .keys()
        .filter_map(|path| path.strip_prefix("shared-storage/"))
    {
        if !source.contains_key(path) {
            counts.saved_only += 1;
            counts.example("missing from source inventory", path);
        }
    }
    Ok(counts)
}

fn transfer(command: &mut Command) -> io::Result<()> {
    // Full mobile backups can write gigabytes of progress text. Only the exit status is evidence.
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        if let Some(exit) = child.try_wait()? {
            return if exit.success() {
                Ok(())
            } else {
                Err(io::Error::other(format!(
                    "transfer helper exited with {exit}"
                )))
            };
        }
        if start.elapsed() >= Duration::from_secs(8 * 60 * 60) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "transfer helper timed out",
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Capture the full shared-storage namespace exposed through authorized ADB, or a trusted
/// MobileBackup2 full logical backup. The live device decides which bytes these interfaces expose.
pub fn acquire_phone_clone(
    transport: Transport,
    id: &str,
    parent: &Path,
) -> io::Result<AcquisitionReport> {
    if transport == Transport::Camera {
        return Err(invalid("choose an Android or iOS phone"));
    }
    let mut authorized = detect_devices(transport)?
        .into_iter()
        .filter(|d| d.id == id && matches!(d.state.as_str(), "device" | "attached"));
    if authorized.next().is_none() || authorized.next().is_some() {
        return Err(invalid("select exactly one connected, authorized phone"));
    }
    let started = now_ms();
    let (staging, data) = stage(parent)?;
    let android = transport != Transport::Ios;
    let mut coverage = CloneCoverage {
        level: if android {
            "shared_storage_logical"
        } else {
            "mobilebackup2_full_logical"
        },
        transport: match transport {
            Transport::Android => "adb_usb",
            Transport::AndroidWireless => "adb_paired_wireless",
            Transport::Ios => "mobilebackup2_trusted_usb",
            Transport::Camera => unreachable!(),
        },
        status: "completed",
        excluded: if android {
            &[
                "Private app storage, secondary users and volumes outside /sdcard",
                "System partitions, unallocated sectors and raw flash",
            ]
        } else {
            &[
                "Items the device or app excludes from computer backups, including certain synced or cloud-only data",
                "System partitions, unallocated sectors and raw flash",
            ]
        },
        issues: Vec::new(),
        source_hashes: None,
    };
    if android {
        let shared = data.join("shared-storage");
        fs::create_dir(&shared)?;
        let mut adb = crate::android_wifi::adb_device_command(id)?;
        adb.args(["-s", id, "pull", "-a", "/sdcard/."]).arg(&shared);
        if let Err(e) = transfer(&mut adb) {
            coverage.issues.push(format!(
                "Shared-storage transfer did not finish: {e}. Some saved files may be incomplete."
            ));
        }
        if let Err(e) = capture_android_info(id, &data) {
            coverage
                .issues
                .push(format!("Device properties unavailable: {e}"));
        }
    } else {
        let mut backup = adapter_command("idevicebackup2")?;
        backup.args(["-u", id, "backup", "--full"]).arg(&data);
        if let Err(e) = transfer(&mut backup) {
            coverage.issues.push(format!("MobileBackup2 did not finish: {e}. Trust the computer and keep the phone connected."));
        }
        if !["Info.plist", "Status.plist", "Manifest.plist"]
            .iter()
            .all(|name| {
                fs::symlink_metadata(data.join(id).join(name))
                    .is_ok_and(|m| m.is_file() && m.len() > 0)
            })
            || !["Manifest.db", "Manifest.mbdb"].iter().any(|name| {
                fs::symlink_metadata(data.join(id).join(name))
                    .is_ok_and(|m| m.is_file() && m.len() > 0)
            })
        {
            coverage
                .issues
                .push("Required backup metadata or file index is missing or empty.".into());
        }
    }
    let initial = inventory(&data)?;
    let verified = inventory(&data)?;
    if verified.files != initial.files || verified.skipped != initial.skipped {
        return Err(invalid("saved capture changed between verification reads"));
    }
    if verified.files.is_empty() {
        return Err(io::Error::other(
            coverage
                .issues
                .first()
                .cloned()
                .unwrap_or_else(|| "The phone supplied no files.".into()),
        ));
    }
    let mut verification = "two_matching_local_reads";
    if android {
        let mut adb = crate::android_wifi::adb_device_command(id)?;
        adb.args(["-s", id, "exec-out", SOURCE_HASH_SCRIPT]);
        match run_adapter_bytes(
            &mut adb,
            Duration::from_secs(8 * 60 * 60),
            None,
            64 * 1024 * 1024,
        )
        .and_then(|bytes| compare_source(&bytes, &verified))
        {
            Ok(detail) => {
                verification = if detail.all_match() {
                    "shared_source_hashes_and_two_local_reads"
                } else {
                    "partial_shared_source_hashes_and_two_local_reads"
                };
                if !detail.all_match() {
                    coverage.issues.push("Source comparison was incomplete or found differences. The live phone may have changed.".into());
                }
                coverage.source_hashes = Some(detail);
            }
            Err(e) => coverage
                .issues
                .push(format!("Device-side source hashes unavailable: {e}")),
        }
    }
    if !coverage.issues.is_empty() {
        coverage.status = "partial";
    }
    let scope = if android {
        "/sdcard shared storage and device properties"
    } else {
        "all data offered by the trusted iOS computer backup service"
    };
    finish_capture(
        staging,
        verified,
        if android {
            "android_forensic_logical_clone"
        } else {
            "ios_forensic_logical_clone"
        },
        id.into(),
        scope.into(),
        started,
        verification,
        Some(coverage),
    )
}
