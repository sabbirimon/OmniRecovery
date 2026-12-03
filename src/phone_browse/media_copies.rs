//! Locate accessible media copies left in shared storage after an original was deleted.
use super::{
    RESULT_BYTES, allowed_path, require_android_phone, shell_quote, trash_candidate, valid_sha256,
    volume_root,
};
use crate::Transport;
use crate::acquisition::run_adapter_bytes;
use crate::android_wifi::adb_device_command;
use crate::catalogue::media_group;
use crate::source::invalid;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::time::Duration;

const MAX_CANDIDATES: usize = 400;
const MAX_HASH_FILES: usize = 128;
const MAX_HASH_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_SIGNATURE_FILES: usize = 160;
const MAX_COMMAND_BYTES: usize = 24 * 1024;

pub(super) fn media(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| !media_group(&ext.to_ascii_lowercase()).is_empty())
}

pub(super) fn source(path: &str) -> &'static str {
    if trash_candidate(path) {
        return "trash";
    }
    let lower = path.to_ascii_lowercase();
    let parts: Vec<_> = lower.split('/').collect();
    let dirs = &parts[..parts.len() - 1];
    if dirs
        .iter()
        .any(|p| matches!(*p, ".thumbnails" | "thumbnails" | ".thumbs" | "thumbs"))
    {
        return "thumbnail_cache";
    }
    if dirs.iter().any(|p| {
        matches!(
            *p,
            "cache" | ".cache" | "pre_cache" | "image_cache" | "images_cache"
        )
    }) {
        return "app_cache";
    }
    if parts
        .windows(2)
        .any(|p| matches!(p, ["whatsapp" | "whatsapp business", "media"]))
        || parts.windows(3).any(|p| {
            matches!(
                p,
                [
                    "android",
                    "media",
                    "com.whatsapp"
                        | "com.whatsapp.w4b"
                        | "org.telegram.messenger"
                        | "org.telegram.messenger.web"
                ]
            )
        })
        || parts.windows(2).any(|p| {
            matches!(
                p,
                [
                    "telegram",
                    "telegram images" | "telegram video" | "telegram audio" | "telegram documents"
                ] | [
                    "pictures" | "movies" | "music" | "download",
                    "telegram" | "messenger" | "signal"
                ]
            )
        })
    {
        return "messaging_attachment";
    }
    if matches!(parts.first(), Some(&"download" | &"downloads")) {
        return "downloads";
    }
    "shared_media"
}

fn matches_name(path: &str, wanted: &str) -> bool {
    let actual = path.rsplit('/').next().unwrap_or("").to_lowercase();
    let actual = actual
        .strip_prefix(".trashed-")
        .and_then(|s| s.split_once('-'))
        .filter(|(expiry, _)| !expiry.is_empty() && expiry.bytes().all(|b| b.is_ascii_digit()))
        .map_or(actual.as_str(), |(_, original)| original);
    if actual == wanted {
        return true;
    }
    let Some((stem, ext)) = actual.rsplit_once('.') else {
        return false;
    };
    let Some((wanted_stem, wanted_ext)) = wanted.rsplit_once('.') else {
        return false;
    };
    ext == wanted_ext
        && stem
            .strip_prefix(wanted_stem)
            .and_then(|suffix| suffix.strip_prefix(" ("))
            .and_then(|n| n.strip_suffix(')'))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

#[derive(Debug, Default)]
struct Candidate {
    by_name: bool,
    by_location: bool,
    hash: bool,
    signature: bool,
}

#[derive(Serialize)]
struct Hit {
    path: String,
    source: &'static str,
    match_basis: &'static str,
    bytes: u64,
    sha256: Option<String>,
    media_kind: Option<&'static str>,
    signature_match: Option<&'static str>,
}

pub(super) fn allowed_scope(scope: &str) -> bool {
    if !allowed_path(scope) {
        return false;
    }
    let lower = scope.to_ascii_lowercase();
    let parts: Vec<_> = lower.split('/').collect();
    match parts.as_slice() {
        ["android", "obb", ..] => false,
        ["android", "data", package, "cache", ..] => {
            package.contains('.')
                && package
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_'))
        }
        ["android", "data", ..] => false,
        _ => true,
    }
}

pub(super) fn opaque_cache_object(path: &str) -> bool {
    if !matches!(source(path), "app_cache" | "thumbnail_cache") {
        return false;
    }
    let name = path.rsplit('/').next().unwrap_or("");
    // These are candidate container names only. A recognizable media header is required for display.
    !name.starts_with('.')
        && (name.rsplit_once('.').is_none_or(|(_, ext)| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "cnt" | "exo" | "dat" | "tmp" | "cache" | "bin"
            )
        }))
}

#[derive(Clone, Copy)]
enum Probe<'a> {
    Metadata,
    Hash(&'a str, u64),
    CacheSignature,
}

fn decode_od(text: &[u8]) -> Option<Vec<u8>> {
    std::str::from_utf8(text)
        .ok()?
        .split_whitespace()
        .map(|hex| {
            if hex.len() != 2 {
                return None;
            }
            u8::from_str_radix(hex, 16).ok()
        })
        .collect()
}

// These are bounded format hints, not decoder or whole-file integrity checks.
fn signature(head: &[u8], tail: &[u8], bytes: u64) -> Option<(&'static str, &'static str)> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")
        && head.len() >= 24
        && head[16..20] != [0; 4]
        && head[20..24] != [0; 4]
    {
        return Some((
            "png",
            if tail.ends_with(b"\x00\x00\x00\x00IEND\xaeB`\x82") {
                "header_and_trailer"
            } else {
                "header_only"
            },
        ));
    }
    if head.starts_with(&[0xff, 0xd8, 0xff]) && head.get(3).is_some_and(|v| *v != 0 && *v != 0xff) {
        return Some((
            "jpeg",
            if tail.ends_with(&[0xff, 0xd9]) {
                "header_and_trailer"
            } else {
                "header_only"
            },
        ));
    }
    if head.starts_with(b"RIFF")
        && head.get(8..12) == Some(b"WEBP")
        && matches!(head.get(12..16), Some(b"VP8 " | b"VP8L" | b"VP8X"))
    {
        let declared = u32::from_le_bytes(head.get(4..8)?.try_into().ok()?) as u64;
        return Some((
            "webp",
            if declared + 8 == bytes {
                "header_and_length"
            } else {
                "header_only"
            },
        ));
    }
    if head.get(4..8) == Some(b"ftyp") && head.len() >= 16 {
        let declared = u32::from_be_bytes(head[..4].try_into().ok()?) as u64;
        let brand = &head[8..12];
        if declared >= 16
            && declared <= bytes
            && brand.iter().all(|b| b.is_ascii_graphic() || *b == b' ')
        {
            return Some(("iso_bmff", "header_only"));
        }
    }
    None
}

fn listing_script(mount: &str, folder: Option<&str>, size: Option<u64>) -> String {
    let root = shell_quote(&folder.map_or(".".to_owned(), |dir| format!("./{dir}")));
    let expected = folder.map_or("\"$base\"".to_owned(), |dir| {
        format!("\"$base\"/{}", shell_quote(dir))
    });
    let filter = size.map_or(String::new(), |x| format!("-size {x}c"));
    format!(
        r#"cd {mount} || exit 1
base=$(pwd -P)
[ -d {root} ] && [ "$(realpath {root})" = {expected} ] || exit 1
{{ state=OK
find {root} -xdev \( -ipath ./Android/data -o -ipath ./Android/obb \) -prune -o -type f {filter} -print0 2>/dev/null || state=PARTIAL
printf '\000%s\000' "$state"; }} | head -c {limit}"#,
        limit = RESULT_BYTES + 1
    )
}

fn read_paths(
    id: &str,
    mount: &str,
    folder: Option<&str>,
    size: Option<u64>,
    mut accept: impl FnMut(&str),
) -> io::Result<bool> {
    let cmd = listing_script(mount, folder, size);
    let bytes = run_adapter_bytes(
        adb_device_command(id)?.args(["-s", id, "exec-out", &cmd]),
        Duration::from_secs(180),
        None,
        (RESULT_BYTES + 1) as u64,
    )?;
    if bytes.is_empty() {
        return Err(invalid(
            "The shared folder could not be opened on the selected phone.",
        ));
    }
    let mut complete = bytes.ends_with(b"\0OK\0") && bytes.len() <= RESULT_BYTES;
    // Only consume NUL-terminated records; a truncated final filename is never a candidate.
    if let Some(end) = bytes.iter().rposition(|v| *v == 0) {
        for raw in bytes[..end]
            .split(|b| *b == 0)
            .filter(|raw| raw.starts_with(b"./"))
        {
            let Some(path) = std::str::from_utf8(&raw[2..])
                .ok()
                .filter(|p| allowed_path(p))
            else {
                complete = false;
                continue;
            };
            if folder.is_none_or(|dir| {
                path.strip_prefix(dir)
                    .is_some_and(|rest| rest.starts_with('/'))
            }) {
                accept(path);
            }
        }
    }
    Ok(complete)
}

// Cache probing reads only the first 32 bytes and the final 12 bytes of each selected candidate.
fn inspect_script(mount: &str, args: &str, probe: Probe) -> String {
    let operation = match probe {
        Probe::Hash(_, len) => {
            format!(
                r#"
    if [ "$size" = "{len}" ]; then
      result=$(sha256sum < "$file") || continue
      digest=${{result%% *}}
      [ "$(stat -c %s "$file")" = "$size" ] || continue
    fi"#
            )
        }
        Probe::Metadata => String::new(),
        Probe::CacheSignature => String::from(
            r#"
    header=$(od -A n -t x1 -v -N 32 "$file") || continue
    trailer=$(tail -c 12 "$file" | od -A n -t x1 -v) || continue"#,
        ),
    };
    format!(
        r#"cd {mount} || exit 1
base=$(pwd -P)
for path in {args}; do
    file="./$path"
    [ -f "$file" ] && [ -r "$file" ] && [ "$(realpath "$file")" = "$base/$path" ] || continue
    size=$(stat -c %s "$file") || continue
    digest='' header='' trailer=''
    {operation}
    printf '%s\000%s\000%s\000%s\000%s\000' "$path" "$size" "$digest" "$header" "$trailer"
done"#
    )
}

fn inspect(
    id: &str,
    mount: &str,
    paths: &[&str],
    probe: Probe,
    candidates: &BTreeMap<String, Candidate>,
    hits: &mut Vec<Hit>,
    limitations: &mut BTreeSet<&'static str>,
) -> io::Result<usize> {
    let requested_hash = match probe {
        Probe::Hash(s, n) => Some((s, n)),
        _ => None,
    };
    let mut hashed = 0;
    let mut start = 0;
    while start < paths.len() {
        let mut args = String::new();
        let mut end = start;
        while end < paths.len() {
            let arg = shell_quote(paths[end]);
            if end > start && (args.len() + arg.len() > MAX_COMMAND_BYTES || end - start >= 32) {
                break;
            }
            args.push_str(&arg);
            args.push(' ');
            end += 1;
        }
        let cmd = inspect_script(mount, &args, probe);
        let raw = run_adapter_bytes(
            adb_device_command(id)?.args(["-s", id, "exec-out", &cmd]),
            Duration::from_secs(300),
            None,
            256 * 1024,
        )?;
        let fields: Vec<_> = raw.split(|b| *b == 0).collect();
        let mut seen = BTreeSet::new();
        for row in fields.as_chunks::<5>().0 {
            let Ok(path) = std::str::from_utf8(row[0]) else {
                continue;
            };
            if !paths[start..end].contains(&path) || !seen.insert(path) {
                continue;
            }
            let Some(size) = std::str::from_utf8(row[1])
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
            else {
                limitations.insert("unreadable_or_changed");
                continue;
            };
            if size == 0 {
                continue;
            }
            let digest = std::str::from_utf8(row[2])
                .ok()
                .filter(|hash| valid_sha256(hash));
            if requested_hash.is_some_and(|(_, len)| len == size) {
                if digest.is_none() {
                    limitations.insert("unreadable_or_changed");
                } else {
                    hashed += 1;
                }
            }
            let verified_signature = if matches!(probe, Probe::CacheSignature) {
                let (Some(head), Some(tail)) = (decode_od(row[3]), decode_od(row[4])) else {
                    limitations.insert("unreadable_or_changed");
                    continue;
                };
                if head.len() as u64 != size.min(32) || tail.len() as u64 != size.min(12) {
                    limitations.insert("unreadable_or_changed");
                    continue;
                }
                let Some(format) = signature(&head, &tail, size) else {
                    continue;
                };
                Some(format)
            } else {
                None
            };
            let c = &candidates[path];
            let basis = if requested_hash.is_some_and(|(ref_hash, len)| {
                len == size && digest.is_some_and(|h| h.eq_ignore_ascii_case(ref_hash))
            }) {
                "sha256_and_size"
            } else if c.by_name {
                "filename"
            } else if c.by_location {
                "location"
            } else {
                continue;
            };
            hits.push(Hit {
                path: path.to_owned(),
                source: source(path),
                match_basis: basis,
                bytes: size,
                sha256: digest.map(str::to_owned),
                media_kind: verified_signature.map(|(kind, _)| kind),
                signature_match: verified_signature.map(|(_, confidence)| confidence),
            });
        }
        if seen.len() != end - start {
            limitations.insert("unreadable_or_changed");
        }
        start = end;
    }
    Ok(hashed)
}

/// Search accessible Android shared files, preserving the distinction between a known copy and a lead.
/// A scope is relative to the selected shared volume. The phone is never written by this operation.
pub fn find_android_media_copies(
    transport: Transport,
    id: &str,
    volume: &str,
    folder: Option<&str>,
    name: Option<&str>,
    reference: Option<(&str, u64)>,
) -> io::Result<Value> {
    let mount = volume_root(volume)?;
    let folder = folder.filter(|f| !f.is_empty());
    if folder.is_some_and(|f| !allowed_scope(f)) {
        return Err(invalid(
            "Choose a shared folder or the specific shared cache Android/data/<package>/cache. Android/obb is excluded.",
        ));
    }
    let name = name.filter(|n| !n.is_empty());
    if name.is_some_and(|n| n.len() > 255 || n.contains('/') || !allowed_path(n) || !media(n)) {
        return Err(invalid(
            "Enter one photo, video or audio filename, including its extension.",
        ));
    }
    if reference.is_some_and(|(hash, len)| !valid_sha256(hash) || len == 0) {
        return Err(invalid(
            "A reference needs a 64-digit SHA-256 and a positive file size.",
        ));
    }
    require_android_phone(transport, id)?;
    let wanted = name.map(str::to_lowercase);
    let mut candidates = BTreeMap::<String, Candidate>::new();
    let mut limitations = BTreeSet::new();
    let mut hash_paths = Vec::new();
    if let Some((_, size)) = reference {
        let budget = (MAX_HASH_BYTES / size).min(MAX_HASH_FILES as u64) as usize;
        if !read_paths(id, &mount, folder, Some(size), |path| {
            if hash_paths.len() >= budget {
                limitations.insert("hash_budget");
                return;
            }
            let by_name = wanted.as_deref().is_some_and(|n| matches_name(path, n));
            candidates.insert(
                path.to_owned(),
                Candidate {
                    by_name,
                    by_location: false,
                    hash: true,
                    signature: false,
                },
            );
            hash_paths.push(path.to_owned());
        })? {
            limitations.insert("incomplete_listing");
        }
    }
    if wanted.is_some() || reference.is_none() {
        let mut count = 0;
        let mut probes = 0;
        if !read_paths(id, &mount, folder, None, |path| {
            let probe =
                !media(path) && folder.is_some() && wanted.is_none() && opaque_cache_object(path);
            if !probe && !media(path) {
                return;
            }
            let by_name = wanted.as_deref().is_some_and(|n| matches_name(path, n));
            let by_location = wanted.is_none() && source(path) != "shared_media";
            if !(by_name || by_location) || candidates.contains_key(path) {
                return;
            }
            if probe && probes >= MAX_SIGNATURE_FILES {
                limitations.insert("signature_budget");
                return;
            }
            if count >= MAX_CANDIDATES {
                limitations.insert("candidate_limit");
                return;
            }
            count += 1;
            if probe {
                probes += 1;
            }
            candidates.insert(
                path.to_owned(),
                Candidate {
                    by_name,
                    by_location,
                    hash: false,
                    signature: probe,
                },
            );
        })? {
            limitations.insert("incomplete_listing");
        }
    }
    let mut hits = Vec::new();
    let hash_paths: Vec<_> = hash_paths.iter().map(String::as_str).collect();
    let others: Vec<_> = candidates
        .iter()
        .filter_map(|(path, c)| (!c.hash && !c.signature).then_some(path.as_str()))
        .collect();
    let hashed = if let Some((hash, len)) = reference {
        inspect(
            id,
            &mount,
            &hash_paths,
            Probe::Hash(hash, len),
            &candidates,
            &mut hits,
            &mut limitations,
        )?
    } else {
        0
    };
    let probes: Vec<_> = candidates
        .iter()
        .filter_map(|(p, c)| c.signature.then_some(p.as_str()))
        .collect();
    inspect(
        id,
        &mount,
        &probes,
        Probe::CacheSignature,
        &candidates,
        &mut hits,
        &mut limitations,
    )?;
    inspect(
        id,
        &mount,
        &others,
        Probe::Metadata,
        &candidates,
        &mut hits,
        &mut limitations,
    )?;
    let rank = |basis| match basis {
        "sha256_and_size" => 0,
        "filename" => 1,
        _ => 2,
    };
    hits.sort_by(|a, b| {
        rank(a.match_basis)
            .cmp(&rank(b.match_basis))
            .then_with(|| a.path.cmp(&b.path))
    });
    Ok(
        json!({"schema_version":1,"volume":volume,"folder":folder,"name":name,
        "reference_sha256":reference.map(|(hash,_)|hash),"reference_bytes":reference.map(|(_,len)|len),
        "counts":{"exact_copies":hits.iter().filter(|h|h.match_basis=="sha256_and_size").count(),
            "name_candidates":hits.iter().filter(|h|h.match_basis=="filename").count(),
            "location_candidates":hits.iter().filter(|h|h.match_basis=="location").count(),
            "cache_headers_examined":probes.len(),"hashes_attempted":hash_paths.len(),"hashes_completed":hashed},
        "partial":!limitations.is_empty(),"limitations":limitations,"items":hits}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_media_recognition_distinguishes_evidence_strength() {
        let mut png = Vec::from(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice());
        png.extend(2u32.to_be_bytes());
        png.extend(3u32.to_be_bytes());
        let png_end = b"\0\0\0\0IEND\xaeB`\x82";
        assert_eq!(
            signature(&png, png_end, 100),
            Some(("png", "header_and_trailer"))
        );
        assert_eq!(signature(&png, b"", 100), Some(("png", "header_only")));
        assert_eq!(
            signature(b"RIFF\x24\0\0\0WEBPVP8X", b"", 44),
            Some(("webp", "header_and_length"))
        );
        assert_eq!(
            signature(b"RIFF\x24\0\0\0WEBPVP8X", b"", 30),
            Some(("webp", "header_only"))
        );
        assert_eq!(signature(b"RIFF\x24\0\0\0WAVEfmt ", b"", 44), None);
        assert_eq!(signature(b"\0\0\0\x80ftypisom\0\0\0\0", b"", 24), None);
        assert!(allowed_scope(
            "Android/data/com.example.browser/cache/pre_cache"
        ));
        assert!(!allowed_scope("Android/data/com.example.browser"));
        assert!(!allowed_scope("Android/data/com.example.browser/../cache"));
        assert!(!allowed_scope("Android/obb"));
    }
}
