use std::io;
use std::path::Path;
use std::time::Duration;

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

use crate::acquisition::run_adapter;
use crate::android_wifi::adb_device_command;
use crate::catalogue::classify;
use crate::source::invalid;
use crate::{ExportFile, FileCategory, Transport, detect_devices, verify_file};

mod live_gallery;
pub use live_gallery::recover_live_gallery_cache;
mod retained;
pub use retained::{CacheRun, recover_cache_candidates};
mod media_copies;
pub use media_copies::find_android_media_copies;

const RESULT_BYTES: usize = 24 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum PhoneCategory {
    Photos,
    Videos,
    Music,
    Documents,
    Downloads,
    Trash,
    Hidden,
    Encrypted,
    CacheRemnants,
    Thumbnails,
    Files,
}

impl PhoneCategory {
    fn category(self) -> Option<FileCategory> {
        match self {
            Self::Photos => Some(FileCategory::Photo),
            Self::Videos => Some(FileCategory::Video),
            Self::Music => Some(FileCategory::Audio),
            Self::Documents => Some(FileCategory::Document),
            Self::CacheRemnants
            | Self::Thumbnails
            | Self::Encrypted
            | Self::Hidden
            | Self::Trash
            | Self::Downloads
            | Self::Files => None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct LivePhoneFile {
    pub path: String,
    pub category: FileCategory,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_store_id: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct LivePhoneFiles {
    pub entries: Vec<LivePhoneFile>,
    pub partial: bool,
    pub folders: Vec<String>,
    pub examined: usize,
    pub folder: Option<String>,
    pub volume: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_store: Option<MediaStoreCoverage>,
}

#[derive(Debug, Serialize)]
pub struct MediaStoreCoverage {
    pub queried: bool,
    pub records: usize,
    pub without_readable_path: usize,
}

pub(crate) fn require_android_phone(transport: Transport, id: &str) -> io::Result<()> {
    if !matches!(transport, Transport::Android | Transport::AndroidWireless) {
        return Err(invalid("choose an Android USB or paired Wi-Fi connection"));
    }
    let targets = detect_devices(transport)?
        .into_iter()
        .filter(|device| device.id == id && device.state == "device")
        .count();
    if targets != 1 {
        return Err(invalid(
            "connect the selected Android phone and approve debugging",
        ));
    }
    Ok(())
}

fn allowed_path(relative: &str) -> bool {
    !relative.is_empty()
        && relative.len() <= 4096
        && !relative.chars().any(|c| c.is_control() || c == '\u{fffd}')
        && relative
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".."))
}

pub(crate) fn trash_candidate(path: &str) -> bool {
    let mut parts = path.rsplit('/');
    let name = parts.next().unwrap_or_default().to_ascii_lowercase();
    if let Some((expiry, original)) = name
        .strip_prefix(".trashed-")
        .and_then(|v| v.split_once('-'))
        && !expiry.is_empty()
        && expiry.bytes().all(|b| b.is_ascii_digit())
        && !original.is_empty()
    {
        return true;
    }
    parts.any(|dir| {
        let dir = dir.to_ascii_lowercase();
        matches!(
            dir.as_str(),
            ".trash"
                | ".trashbin"
                | ".trashed"
                | ".recycle"
                | ".recyclebin"
                | "$recycle.bin"
                | "recyclebin"
        ) || dir
            .strip_prefix(".trash-")
            .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
    })
}

fn parse_phone_files(output: &str, category: PhoneCategory) -> LivePhoneFiles {
    let partial = !output.ends_with("\0OK\0") || output.len() > RESULT_BYTES;
    let mut report = LivePhoneFiles {
        entries: Vec::new(),
        folders: Vec::new(),
        examined: 0,
        partial,
        folder: None,
        volume: "internal".into(),
        media_store: None,
    };
    let mut directories = false;
    for name in output
        .rsplit_once('\0')
        .map_or("", |(complete, _)| complete)
        .split('\0')
    {
        if name == "DIRECTORIES" {
            directories = true;
            continue;
        }
        let (name, directory) = match name.as_bytes().first() {
            Some(b'F') => (&name[1..], false),
            Some(b'D') => (&name[1..], true),
            _ => (name, directories),
        };
        let Some(path) = name
            .strip_prefix("./")
            .or_else(|| name.strip_prefix("/sdcard/"))
            .filter(|p| allowed_path(p))
        else {
            continue;
        };
        if directory {
            report.folders.push(path.to_owned());
            continue;
        }
        report.examined += 1;
        let kind = classify(path);
        let matches = match category {
            PhoneCategory::Trash => trash_candidate(path),
            PhoneCategory::Thumbnails => thumbnail_candidate(path),
            PhoneCategory::CacheRemnants => retained::method(path).is_some(),
            PhoneCategory::Encrypted => encrypted_name(path),
            PhoneCategory::Hidden => path.split('/').any(|p| p.starts_with('.')),
            PhoneCategory::Downloads => {
                matches!(path.split('/').next(), Some("Download" | "Downloads"))
            }
            _ => category.category().is_none_or(|required| required == kind),
        };
        if matches {
            report.entries.push(LivePhoneFile {
                path: path.to_owned(),
                category: kind,
                deleted_at: None,
                media_store_id: None,
                expires_at: path.rsplit('/').next().and_then(|n| {
                    n.to_ascii_lowercase()
                        .strip_prefix(".trashed-")
                        .and_then(|v| v.split_once('-'))
                        .and_then(|(t, _)| t.parse::<u64>().ok())
                }),
            });
        }
    }
    report.entries.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    report.folders.sort_unstable();
    report
}

fn thumbnail_candidate(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let mut parts = lower.rsplit('/');
    let filename = parts.next().unwrap_or_default();
    filename.starts_with(".thumbdata")
        || parts.any(|p| {
            matches!(p, ".thumbnails" | "thumbnails" | "thumbs" | ".thumbs")
                || (matches!(p, "cache" | ".cache")
                    && matches!(classify(path), FileCategory::Photo | FileCategory::Video))
        })
}

fn apply_deletion_dates(report: &mut LivePhoneFiles, records: &str) {
    use std::collections::HashMap;
    let mut dates = HashMap::new();
    let mut parts = records.split_terminator('\0');
    while let (Some(info), Some(timestamp)) = (parts.next(), parts.next()) {
        let Some((bin, name)) = info.rsplit_once("/info/") else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".trashinfo") else {
            continue;
        };
        if let Ok(time) = timestamp.parse::<u64>() {
            dates.insert(info.to_string(), time);
            dates.insert(format!("{bin}/files/{stem}"), time);
        }
    }
    for entry in &mut report.entries {
        entry.deleted_at = dates.get(&entry.path).copied();
    }
    report
        .entries
        .sort_by_key(|e| std::cmp::Reverse(e.deleted_at));
}

fn merge_media_store(report: &mut LivePhoneFiles, output: &str) {
    use std::collections::HashMap;
    let mut lines = output.lines();
    let root = lines.next().unwrap_or("").trim_end_matches('/');
    let mut coverage = MediaStoreCoverage {
        queried: false,
        records: 0,
        without_readable_path: 0,
    };
    let mut indices: HashMap<String, usize> = report
        .entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.path.clone(), i))
        .collect();
    let prefix = format!("{root}/");
    for line in lines {
        if line.trim() == "No result found." {
            coverage.queried = true;
            continue;
        }
        let Some((_, fields)) = line
            .strip_prefix("Row: ")
            .and_then(|r| r.split_once(" _id="))
        else {
            continue;
        };
        let Some((id, fields)) = fields.split_once(", is_trashed=1, date_expires=") else {
            continue;
        };
        let Ok(id) = id.parse::<u64>() else { continue };
        let Some((expiry, absolute)) = fields.split_once(", _data=") else {
            continue;
        };
        coverage.queried = true;
        coverage.records += 1;
        let Some(path) = absolute
            .strip_prefix(&prefix)
            .filter(|path| allowed_path(path))
        else {
            coverage.without_readable_path += 1;
            continue;
        };
        let i = *indices.entry(path.to_owned()).or_insert_with(|| {
            report.entries.push(LivePhoneFile {
                path: path.to_owned(),
                category: classify(path),
                deleted_at: None,
                expires_at: None,
                media_store_id: None,
            });
            report.entries.len() - 1
        });
        report.entries[i].media_store_id = Some(id);
        if let Ok(time) = expiry.parse() {
            report.entries[i].expires_at = Some(time);
        }
    }
    report.media_store = Some(coverage);
}

fn query_media_store(id: &str, volume: &str, mount: &str, report: &mut LivePhoneFiles) {
    let database = if volume == "internal" {
        "external_primary".to_string()
    } else {
        volume.to_ascii_lowercase()
    };
    // Android's content CLI requires an escaped colon inside the Bundle key.
    let script = format!(
        r#"realpath {mount}; content query --uri content://media/{database}/file --projection _id:is_trashed:date_expires:_data --where 'is_trashed=1' --extra 'android\:query-arg-match-trashed:i:3'"#
    );
    let result = adb_device_command(id).and_then(|mut command| {
        run_adapter(
            command.args(["-s", id, "exec-out", &script]),
            Duration::from_secs(25),
        )
    });
    merge_media_store(report, result.as_deref().unwrap_or(""));
}
fn read_trash_dates(id: &str, mount: &str, report: &mut LivePhoneFiles) -> io::Result<()> {
    let mut args = String::new();
    for entry in &report.entries {
        if entry.path.ends_with(".trashinfo") && entry.path.contains("/info/") {
            if args.len() + entry.path.len() > 20000 {
                report.partial = true;
                break;
            }
            args.push(' ');
            args.push_str(&shell_quote(&entry.path));
        }
    }
    if args.is_empty() {
        return Ok(());
    }
    // Convert the Trash Info local timestamp using the handset's own timezone.
    let script = format!(
        r#"cd {mount} || exit 1
    for f in {args}; do
      [ -f "$f" ] && [ "$(realpath "$f")" = "$(pwd -P)/$f" ] || continue
      d=$(head -c 8192 "./$f" | sed -n 's/^DeletionDate=//p' | head -n 1 | tr T ' ')
      [ -n "$d" ] || continue
      stamp=$(date -d "$d" +%s 2>/dev/null) || continue
      printf '%s\000%s\000' "$f" "$stamp"
    done"#
    );
    let result = run_adapter(
        adb_device_command(id)?.args(["-s", id, "exec-out", &script]),
        Duration::from_secs(35),
    )?;
    apply_deletion_dates(report, &result);
    Ok(())
}

fn encrypted_name(path: &str) -> bool {
    let name = path
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    [
        ".gpg",
        ".pgp",
        ".age",
        ".aes",
        ".enc",
        ".crypt",
        ".crypt12",
        ".crypt14",
        ".crypt15",
        ".kdbx",
        ".hc",
        ".omniclone",
    ]
    .iter()
    .any(|suffix| name.ends_with(suffix))
}

fn volume_root(volume: &str) -> io::Result<String> {
    if volume == "internal" {
        return Ok("/sdcard".into());
    }
    if !matches!(volume.len(), 9 | 36)
        || !volume.contains('-')
        || !volume.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
    {
        return Err(invalid("invalid mounted storage identifier"));
    }
    Ok(format!("/storage/{volume}"))
}

pub fn android_shared_volumes(transport: Transport, id: &str) -> io::Result<Vec<String>> {
    require_android_phone(transport, id)?;
    let output = run_adapter(
        adb_device_command(id)?.args([
            "-s",
            id,
            "exec-out",
            "for v in /storage/*; do [ -d \"$v\" ] && printf '%s\\n' \"${v##*/}\"; done",
        ]),
        Duration::from_secs(12),
    )?;
    let mut volumes = vec!["internal".to_string()];
    volumes.extend(
        output
            .lines()
            .map(str::trim)
            .filter(|v| *v != "internal" && volume_root(v).is_ok())
            .map(String::from),
    );
    Ok(volumes)
}

pub fn browse_android_volume(
    transport: Transport,
    id: &str,
    category: PhoneCategory,
    volume: &str,
    folder: Option<&str>,
) -> io::Result<LivePhoneFiles> {
    scan_android_volume(transport, id, category, volume, folder, false)
}

pub fn scan_android_volume(
    transport: Transport,
    id: &str,
    category: PhoneCategory,
    volume: &str,
    folder: Option<&str>,
    quick: bool,
) -> io::Result<LivePhoneFiles> {
    let mount = volume_root(volume)?;
    let listing = read_listing(transport, id, &mount, folder, quick)?;
    report_listing(&listing, id, category, volume, &mount, folder)
}

/// Apply several checks to one shared-storage listing from the same authorized device.
pub fn scan_android_categories(
    transport: Transport,
    id: &str,
    volume: &str,
    categories: &[PhoneCategory],
) -> io::Result<Vec<io::Result<LivePhoneFiles>>> {
    let mount = volume_root(volume)?;
    let listing = read_listing(transport, id, &mount, None, false)?;
    Ok(categories
        .iter()
        .map(|&category| report_listing(&listing, id, category, volume, &mount, None))
        .collect())
}

fn read_listing(
    transport: Transport,
    id: &str,
    mount: &str,
    folder: Option<&str>,
    quick: bool,
) -> io::Result<String> {
    require_android_phone(transport, id)?;
    let listing = if let Some(dir) = folder {
        if !dir.is_empty() && !allowed_path(dir) {
            return Err(invalid("invalid shared folder"));
        }
        let root = if dir.is_empty() {
            ".".to_owned()
        } else {
            format!("./{dir}")
        };
        let quoted = shell_quote(&root);
        let suffix = shell_quote(if dir.is_empty() { "" } else { dir });
        format!(
            r#"base=$(pwd -P); expected="$base"; if [ -n {suffix} ]; then expected="$base"/{suffix}; fi
          [ -d {quoted} ] && [ "$(realpath {quoted})" = "$expected" ] || exit 1
          if [ -x /system/bin/printf ] && find . -maxdepth 0 -exec /system/bin/printf '' {{}} + >/dev/null 2>&1; then
            find {quoted} -mindepth 1 -maxdepth 1 \( -type f -exec /system/bin/printf 'F%s\000' {{}} + \) -o \( -type d -exec /system/bin/printf 'D%s\000' {{}} + \) 2>/dev/null || state=PARTIAL
          else
            find {quoted} -mindepth 1 -maxdepth 1 -type f -print0 2>/dev/null || state=PARTIAL
            printf 'DIRECTORIES\000'
            find {quoted} -mindepth 1 -maxdepth 1 -type d -print0 2>/dev/null || state=PARTIAL
          fi"#
        )
    } else if quick {
        String::from("find . -xdev -maxdepth 4 -type f -print0 2>/dev/null || state=PARTIAL")
    } else {
        String::from("find . -xdev -type f -print0 2>/dev/null || state=PARTIAL")
    };
    // The completion marker distinguishes device-side access errors from an empty result.
    let script = format!(
        "cd {mount} || exit 1\n{{ state=OK\n{listing}\nprintf '\\000%s\\000' \"$state\"; }} | head -c {}",
        RESULT_BYTES + 1
    );
    let bytes = crate::acquisition::run_adapter_bytes(
        adb_device_command(id)?.args(["-s", id, "exec-out", &script]),
        Duration::from_secs(180),
        None,
        (RESULT_BYTES + 1) as u64,
    )?;
    if bytes.is_empty() {
        return Err(invalid(
            "shared folder could not be opened on the selected phone",
        ));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn report_listing(
    listing: &str,
    id: &str,
    category: PhoneCategory,
    volume: &str,
    mount: &str,
    folder: Option<&str>,
) -> io::Result<LivePhoneFiles> {
    let mut report = parse_phone_files(listing, category);
    if matches!(category, PhoneCategory::Trash) {
        query_media_store(id, volume, mount, &mut report);
        read_trash_dates(id, mount, &mut report)?;
    }
    report.volume = volume.to_string();
    report.folder = folder.map(str::to_owned);
    Ok(report)
}

/// Read direct children, including empty directories, without following symbolic links.
pub fn browse_android_directory(
    transport: Transport,
    id: &str,
    folder: &str,
) -> io::Result<LivePhoneFiles> {
    browse_android_volume(
        transport,
        id,
        PhoneCategory::Files,
        "internal",
        Some(folder),
    )
}

/// Search readable files throughout the selected phone's primary shared storage.
pub fn browse_android_files(
    transport: Transport,
    id: &str,
    category: PhoneCategory,
) -> io::Result<LivePhoneFiles> {
    browse_android_volume(transport, id, category, "internal", None)
}

fn valid_sha256(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Read a regular shared file within a caller-selected memory budget.
pub fn read_phone_preview_bytes(
    transport: Transport,
    id: &str,
    volume: &str,
    path: &str,
    limit: usize,
) -> io::Result<Vec<u8>> {
    if !allowed_path(path) || limit == 0 || limit > 32 * 1024 * 1024 {
        return Err(invalid("Invalid shared file or preview limit."));
    }
    let mount = volume_root(volume)?;
    require_android_phone(transport, id)?;
    let check = shared_file_check(&mount, path);
    let script = format!(
        r#"{check} || exit 1
n=$(wc -c < "$file") && [ "$n" -le {limit} ] || {{ printf OVERSIZE; exit 0; }}
head -c {} "$file" || exit 1
digest=$(sha256sum < "$file") && printf '%s' "${{digest%% *}}" || exit 1"#,
        limit + 1
    );
    let mut bytes = crate::acquisition::run_adapter_bytes(
        adb_device_command(id)?.args(["-s", id, "exec-out", &script]),
        Duration::from_secs(60),
        None,
        limit as u64 + 64,
    )?;
    use sha2::{Digest, Sha256};
    if bytes == b"OVERSIZE" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("File exceeds the {} MiB read limit.", limit / (1024 * 1024)),
        ));
    }
    let end = bytes
        .len()
        .checked_sub(64)
        .ok_or_else(|| invalid("Incomplete phone file"))?;
    if end > limit || hex::encode(Sha256::digest(&bytes[..end])).as_bytes() != &bytes[end..] {
        return Err(invalid(
            "File changed during the phone read. Refresh and retry.",
        ));
    }
    bytes.truncate(end);
    Ok(bytes)
}

/// Read one selected JPEG or PNG from shared storage into a display-sized preview.
pub fn preview_android_photo(transport: Transport, id: &str, path: &str) -> io::Result<Vec<u8>> {
    preview_volume_photo(transport, id, "internal", path)
}

pub fn preview_volume_photo(
    transport: Transport,
    id: &str,
    volume: &str,
    path: &str,
) -> io::Result<Vec<u8>> {
    let mount = volume_root(volume)?;
    const MAX_BYTES: u64 = 16 * 1024 * 1024;
    if !allowed_path(path) || classify(path) != FileCategory::Photo {
        return Err(invalid("choose a photo from a shared folder"));
    }
    require_android_phone(transport, id)?;
    let check = shared_file_check(&mount, path);
    let script = format!(
        "{check} && [ \"$(wc -c < \"$file\")\" -le {MAX_BYTES} ] && head -c {} \"$file\"",
        MAX_BYTES + 1
    );
    let bytes = crate::acquisition::run_adapter_bytes(
        adb_device_command(id)?.args(["-s", id, "exec-out", &script]),
        Duration::from_secs(30),
        None,
        MAX_BYTES,
    )?;
    display_image(
        bytes,
        1280,
        "Preview supports readable JPEG and PNG photos up to 16 MiB and 32 megapixels. Use Save copy for this file.",
    )
}

/// Read one frame from an authorized Android display without creating a phone file.
pub fn device_screen_frame(transport: Transport, id: &str) -> io::Result<Vec<u8>> {
    device_screen_frame_sized(transport, id, 720)
}

pub fn device_screen_frame_sized(transport: Transport, id: &str, edge: u32) -> io::Result<Vec<u8>> {
    let edge = edge.clamp(320, 2048);
    if transport == Transport::Ios {
        use std::io::Read;
        if !detect_devices(transport)?
            .iter()
            .any(|d| d.id == id && d.state == "attached")
        {
            return Err(invalid("reconnect and trust the selected iPhone or iPad"));
        }
        let mut cmd = crate::acquisition::adapter_command("idevicescreenshot")?;
        let temp = tempfile::tempdir()?;
        let target = temp.path().join("frame.png");
        run_adapter(cmd.args(["-u",id]).arg(&target),Duration::from_secs(12))
            .map_err(|_| invalid("iOS screenshot service unavailable. Check pairing and the compatible mounted developer image."))?;
        let mut bytes = vec![];
        std::fs::File::open(target)?
            .take(24 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > 24 * 1024 * 1024 {
            return Err(invalid("screen image exceeded size limit"));
        }
        return display_image(bytes, edge, "This device must return a PNG screenshot.");
    }
    require_android_phone(transport, id)?;
    let bytes = crate::acquisition::run_adapter_bytes(
        adb_device_command(id)?.args(["-s", id, "exec-out", "screencap", "-p"]),
        Duration::from_secs(12),
        None,
        24 * 1024 * 1024,
    )?;
    display_image(
        bytes,
        edge,
        "The phone did not return a readable screen frame.",
    )
}

pub fn phone_image_thumbnail(bytes: Vec<u8>) -> io::Result<Vec<u8>> {
    display_image(
        bytes,
        1280,
        "Could not decode the photo within preview limits.",
    )
}

fn display_image(bytes: Vec<u8>, max_edge: u32, message: &'static str) -> io::Result<Vec<u8>> {
    use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
    use std::io::Cursor;
    let unsupported = || invalid(message);
    let format = image::guess_format(&bytes).map_err(|_| unsupported())?;
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP | ImageFormat::Bmp
    ) {
        return Err(unsupported());
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(12000);
    limits.max_image_height = Some(12000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| unsupported())?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > 32_000_000 {
        return Err(unsupported());
    }
    let orientation = decoder.orientation().map_err(|_| unsupported())?;
    let photo = DynamicImage::from_decoder(decoder).map_err(|_| unsupported())?;
    let mut preview = photo.thumbnail(max_edge, max_edge);
    preview.apply_orientation(orientation);
    let mut encoded = Cursor::new(Vec::new());
    preview
        .write_to(&mut encoded, ImageFormat::Png)
        .map_err(io::Error::other)?;
    Ok(encoded.into_inner())
}

fn shared_file_check(mount: &str, relative: &str) -> String {
    format!(
        "base=$(realpath {mount}) && file=$(realpath {}) && \
         [ \"$file\" = \"$base\"/{} ] && [ -f \"$file\" ]",
        shell_quote(&format!("{mount}/{relative}")),
        shell_quote(relative)
    )
}

/// Export one file to a new local path and compare its digest with the phone.
pub fn export_android_file(
    transport: Transport,
    id: &str,
    relative: &str,
    destination: &Path,
) -> io::Result<ExportFile> {
    export_volume_file(transport, id, "internal", relative, destination)
}

pub fn export_volume_file(
    transport: Transport,
    id: &str,
    volume: &str,
    relative: &str,
    destination: &Path,
) -> io::Result<ExportFile> {
    export_verified_volume_file(transport, id, volume, relative, destination, None, None)
}

/// Publish a verified copy only if it still matches the selected search result.
pub fn export_verified_volume_file(
    transport: Transport,
    id: &str,
    volume: &str,
    relative: &str,
    destination: &Path,
    expected_sha256: Option<&str>,
    expected_bytes: Option<u64>,
) -> io::Result<ExportFile> {
    let mount = volume_root(volume)?;
    if !allowed_path(relative) {
        return Err(invalid("choose a file from a standard shared folder"));
    }
    if let Some(hash) = expected_sha256
        && !valid_sha256(hash)
    {
        return Err(invalid("expected SHA-256 must have 64 hexadecimal digits"));
    }
    require_android_phone(transport, id)?;
    let remote = format!("{mount}/{relative}");
    let check = format!(
        "{} && sha256sum \"$file\"",
        shared_file_check(&mount, relative)
    );
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let staging = tempfile::NamedTempFile::new_in(parent)?.into_temp_path();
    let expected = run_adapter(
        adb_device_command(id)?.args(["-s", id, "exec-out", &check]),
        Duration::from_secs(300),
    )?;
    let expected_digest = expected
        .split_whitespace()
        .next()
        .filter(|digest| digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(|| invalid("the phone file is inaccessible or outside the shared folder"))?;
    run_adapter(
        adb_device_command(id)?
            .args(["-s", id, "pull", &remote])
            .arg(&staging),
        Duration::from_secs(30 * 60),
    )?;
    let actual = verify_file(&staging)?;
    if !expected_digest.eq_ignore_ascii_case(&actual.sha256) {
        return Err(invalid("the exported file did not match its phone SHA-256"));
    }
    if expected_sha256.is_some_and(|hash| !hash.eq_ignore_ascii_case(&actual.sha256))
        || expected_bytes.is_some_and(|length| length != actual.length)
    {
        return Err(invalid(
            "The selected media has changed since the search. Search again before saving.",
        ));
    }
    staging
        .persist_noclobber(destination)
        .map_err(|error| error.error)?;
    Ok(actual)
}

#[cfg(test)]
mod trash_tests {
    use super::*;

    #[test]
    fn system_trash_rows_are_merged_with_filesystem_candidates() {
        let mut report =
            parse_phone_files("./DCIM/.trashed-123-demo.jpg\0OK\0", PhoneCategory::Trash);
        merge_media_store(
            &mut report,
            "/storage/emulated/0\nRow: 0 _id=5, is_trashed=1, date_expires=123, _data=/storage/emulated/0/DCIM/.trashed-123-demo.jpg\nRow: 1 _id=7, is_trashed=1, date_expires=99, _data=/storage/emulated/0/Other/regular.jpg",
        );
        assert_eq!(report.entries.len(), 2);
        assert_eq!(report.entries[0].media_store_id, Some(5));
        assert_eq!(report.media_store.as_ref().unwrap().records, 2);
    }
    #[test]
    fn timestamps_distinguish_expiry_deletion_and_cache_files() {
        let mut report = parse_phone_files(
            "./.Trash-1000/files/p.png\0./.Trash-1000/info/p.png.trashinfo\0./DCIM/.trashed-1800000000-other.jpg\0OK\0",
            PhoneCategory::Trash,
        );
        apply_deletion_dates(
            &mut report,
            ".Trash-1000/info/p.png.trashinfo\x001790000000\0",
        );
        assert_eq!(report.entries[0].deleted_at, Some(1790000000));
        let other = report
            .entries
            .iter()
            .find(|e| e.path.contains(".trashed-"))
            .unwrap();
        assert_eq!(other.deleted_at, None);
        assert_eq!(other.expires_at, Some(1800000000));
        assert!(thumbnail_candidate("DCIM/.thumbnails/preview.jpg"));
        assert!(!thumbnail_candidate("Pictures/normal.jpg"));
    }
    #[test]
    fn lists_empty_hidden_and_encrypted_items_across_shared_folders() {
        let listing = "./root.txt\0./NewFolder/.vault/blob.enc\0./.Trash-1000/files/x.pdf\0DIRECTORIES\0./empty\0./NewFolder\0./.hidden\0\0OK\0";
        let normal = parse_phone_files(listing, PhoneCategory::Files);
        assert_eq!(normal.folders.len(), 3);
        assert_eq!(normal.examined, 3);
        assert_eq!(
            parse_phone_files(listing, PhoneCategory::Hidden)
                .entries
                .len(),
            2
        );
        assert_eq!(
            parse_phone_files(listing, PhoneCategory::Trash)
                .entries
                .len(),
            1
        );
        assert_eq!(
            parse_phone_files(listing, PhoneCategory::Encrypted)
                .entries
                .len(),
            1
        );
        assert!(volume_root("ABCD-1234").is_ok());
        assert!(volume_root("../../data").is_err());
        assert!(!allowed_path("../foo"));
    }
    #[test]
    fn trash_listing_requires_an_expiration_and_an_original_name() {
        let sample = "/sdcard/DCIM/.TrAsHeD-123-picture.jpg\0/sdcard/DCIM/regular.jpg\0/sdcard/Pictures/.trashed-X-photo.jpg\0/sdcard/Pictures/.pending-123-photo.jpg\0OK\0";
        let result = parse_phone_files(sample, PhoneCategory::Trash);
        assert!(!result.partial);
        assert_eq!(result.entries.len(), 1);
        assert_eq!(result.entries[0].path, "DCIM/.TrAsHeD-123-picture.jpg");
        assert!(parse_phone_files(sample.trim_end_matches("OK\0"), PhoneCategory::Trash).partial);
    }
}
