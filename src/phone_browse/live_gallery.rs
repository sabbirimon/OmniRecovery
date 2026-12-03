//! Acquire just one shared Gallery2 region and its optional sibling index.
use super::{
    allowed_path, export_verified_volume_file, require_android_phone, shared_file_check,
    shell_quote, valid_sha256,
};
use crate::Transport;
use crate::acquisition::{now_ms, run_adapter};
use crate::android_wifi::adb_device_command;
use crate::gallery_cache::{INDEX_LIMIT, REGION_LIMIT, extract_gallery_cache_as};
use crate::source::invalid;
use serde_json::{Value, json};
use std::io;
use std::path::Path;
use std::time::Duration;

pub(super) fn permitted(path: &str) -> bool {
    if !allowed_path(path) || path.contains('\\') {
        return false;
    }
    let parts: Vec<_> = path.split('/').collect();
    let Some((base, suffix)) = parts.last().and_then(|s| s.rsplit_once('.')) else {
        return false;
    };
    if base.is_empty() || !matches!(suffix, "0" | "1") {
        return false;
    }
    match parts.as_slice() {
        ["Android", "data", package, "cache", ..] if parts.len() >= 5 => {
            package.contains('.')
                && package.split('.').all(|part| {
                    !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                })
        }
        [
            "Pictures" | "DCIM" | "Download" | "Movies" | "Documents",
            ..,
        ] => parts.len() >= 2,
        _ => false,
    }
}

#[derive(Debug, PartialEq)]
struct FileStamp {
    size: u64,
    sha256: String,
}

// Distinguish a missing sibling from an inaccessible directory. Resolve the parent
// and the file under shared storage before obtaining a size and a bounded fingerprint.
fn stamp(id: &str, path: &str, limit: usize) -> io::Result<Option<FileStamp>> {
    let (parent, _) = path
        .rsplit_once('/')
        .ok_or_else(|| invalid("Choose a shared cache file"))?;
    let quoted_parent = shell_quote(&format!("/sdcard/{parent}"));
    let parent_suffix = shell_quote(parent);
    let remote = shell_quote(&format!("/sdcard/{path}"));
    let check = shared_file_check("/sdcard", path);
    let script = format!(
        r#"base=$(realpath /sdcard) && dir=$(realpath {quoted_parent}) && [ "$dir" = "$base"/{parent_suffix} ] && [ -d "$dir" ] && [ -r "$dir" ] && [ -x "$dir" ] || {{ printf DENIED; exit; }}
if [ ! -e {remote} ] && [ ! -L {remote} ]; then printf MISSING; exit; fi
{check} && [ -r "$file" ] || {{ printf DENIED; exit; }}
bytes=$(wc -c < "$file") && [ "$bytes" -le {limit} ] || {{ printf OVERSIZE; exit; }}
hash=$(sha256sum "$file") || exit 1
printf 'PRESENT %s %s' "$bytes" "${{hash%% *}}""#
    );
    let raw = run_adapter(
        adb_device_command(id)?.args(["-s", id, "exec-out", &script]),
        Duration::from_secs(300),
    )?;
    let fields: Vec<_> = raw.split_whitespace().collect();
    match fields.as_slice() {
        ["MISSING"] => Ok(None),
        ["DENIED"] => Err(invalid(
            "Android could not read the chosen shared Gallery cache folder or file. Check the package, folder and phone permissions.",
        )),
        ["OVERSIZE"] => Err(invalid(
            "Gallery cache file exceeds the supported input size.",
        )),
        ["PRESENT", size, hash] if valid_sha256(hash) => {
            let size = size
                .parse::<u64>()
                .ok()
                .filter(|s| *s <= limit as u64)
                .ok_or_else(|| invalid("Android returned an invalid Gallery cache size"))?;
            Ok(Some(FileStamp {
                size,
                sha256: hash.to_ascii_lowercase(),
            }))
        }
        _ => Err(invalid(
            "Android could not verify the selected Gallery cache file",
        )),
    }
}

pub fn recover_live_gallery_cache(
    transport: Transport,
    id: &str,
    region_path: &str,
    output_parent: &Path,
    mut progress: impl FnMut(&str, u64, Option<u64>),
) -> io::Result<Value> {
    let started = now_ms();
    if !permitted(region_path) {
        return Err(invalid(
            "Choose a .0 or .1 region under Android/data/<package>/cache, Pictures, DCIM, Download, Movies, or Documents.",
        ));
    }
    let scratch = tempfile::Builder::new()
        .prefix(".omnirecovery-gallery-")
        .tempdir_in(output_parent)?;
    progress("verifying", 0, None);
    require_android_phone(transport, id)?;
    let (base, extension) = region_path.rsplit_once('.').unwrap();
    let index_path = format!("{base}.idx");
    let region = stamp(id, region_path, REGION_LIMIT)?
        .ok_or_else(|| invalid("The selected Gallery cache region is missing on the phone."))?;
    let index = stamp(id, &index_path, INDEX_LIMIT)?;
    let local = scratch.path().join(format!("region.{extension}"));
    progress("region", 0, Some(region.size));
    export_verified_volume_file(
        transport,
        id,
        "internal",
        region_path,
        &local,
        Some(&region.sha256),
        Some(region.size),
    )?;
    progress("region", region.size, Some(region.size));
    if let Some(idx) = &index {
        progress("index", 0, Some(idx.size));
        export_verified_volume_file(
            transport,
            id,
            "internal",
            &index_path,
            &local.with_extension("idx"),
            Some(&idx.sha256),
            Some(idx.size),
        )?;
        progress("index", idx.size, Some(idx.size));
    }
    progress("verifying", 0, None);
    if stamp(id, &index_path, INDEX_LIMIT)? != index
        || stamp(id, region_path, REGION_LIMIT)?.as_ref() != Some(&region)
    {
        return Err(invalid(
            "The Gallery cache changed during acquisition. Retry after Gallery finishes updating.",
        ));
    }
    let origin = json!({"transport":transport,"device":id,"volume":"internal","region_path":region_path,
        "region_sha256":region.sha256,"index_path":index.as_ref().map(|_| &index_path),
        "index_sha256":index.as_ref().map(|i|&i.sha256),"source_verified":"phone_digest_before_and_after_transfer"});
    let (report, details) = extract_gallery_cache_as(
        &local,
        output_parent,
        format!("Android shared storage/{region_path}"),
        Some(origin),
        started,
        |done, total| progress("extracting", done, Some(total)),
    )?;
    let output = &report.output;
    progress("completed", 1, Some(1));
    Ok(
        json!({"recovered":details["thumbnails"],"mode":details["mode"],"rejected_records":details["rejected_records"],
        "partial":details["partial"],"records_examined":details["records_examined"],"output":output,
        "manifest":output.join("data").join("gallery-records.json"),"acquisition":output.join("acquisition.json"),
        "region_path":region_path,"source_sha256":details["source_sha256"],"index_sha256":details["index_sha256"]}),
    )
}
