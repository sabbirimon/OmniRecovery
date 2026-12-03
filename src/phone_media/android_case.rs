//! Read the case reports produced by lutfizp/Android-recovery.
//! Re-read and verify only the media named by the collector.
use super::{Entry, MAX_MEDIA, group};
use crate::catalogue_file;
use crate::source::{invalid, open_image, same_file_state};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{self, Read};
use std::path::Path;

const MAX_REPORT_BYTES: u64 = 32 << 20;
const SUMMARY: &str = "metadata/summary.json";
const PREVIEWS: &str = "recovery/metadata/recovery.json";
const TRASH: &str = "trash/metadata/acquisition.json";

pub(super) struct Index {
    pub entries: Vec<Entry>,
    pub reports: Value,
    pub partial: bool,
}

pub(super) struct Attribution {
    pub provenance: &'static str,
    pub sha256: String,
    pub size: Option<u64>,
    pub metadata: Value,
}

fn report(root: &Path, relative: &str) -> io::Result<(Value, String)> {
    let mut f = open_image(&catalogue_file(root, relative)?)?;
    let before = f.metadata()?;
    if before.len() > MAX_REPORT_BYTES {
        return Err(invalid("Android Recovery report exceeds the size limit."));
    }
    let mut bytes = Vec::new();
    (&mut f)
        .take(MAX_REPORT_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 != before.len() || !same_file_state(&before, &f.metadata()?) {
        return Err(invalid(
            "Android Recovery report changed during examination.",
        ));
    }
    Ok((
        serde_json::from_slice(&bytes)?,
        hex::encode(Sha256::digest(&bytes)),
    ))
}

pub(super) fn load(root: &Path) -> io::Result<Option<Index>> {
    // Avoid mistaking ordinary gallery exports for collector cases.
    if !root.join(SUMMARY).is_file()
        || !(root.join("recovery/metadata").is_dir() || root.join("trash/metadata").is_dir())
    {
        return Ok(None);
    }
    let (summary, digest) = report(root, SUMMARY)?;
    if summary["application"] != "Android Recovery" {
        return Ok(None);
    }
    let mut result = Index {
        entries: Vec::new(),
        reports: json!({"case_id": summary["case_id"], "summary_sha256": digest}),
        partial: summary["status"] != "completed",
    };
    for (file, prefix, provenance) in [
        (TRASH, "trash/files/", "collector_trash_payload"),
        (PREVIEWS, "recovery/previews/", "collector_cached_preview"),
    ] {
        let (manifest, digest) = match report(root, file) {
            Ok(r) => r,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                result.partial = true;
                continue;
            }
            Err(e) => return Err(e),
        };
        result.reports[file] = json!(digest);
        result.partial |=
            manifest["truncated"] == true || manifest["failed_count"].as_u64().unwrap_or(0) > 0;
        let rows = manifest["records"]
            .as_array()
            .ok_or_else(|| invalid("Android Recovery case has no record list."))?;
        for row in rows {
            if result.entries.len() == MAX_MEDIA {
                result.partial = true;
                break;
            }
            if file == TRASH && (row["role"] != "payload" || row["status"] != "captured") {
                continue;
            }
            let physical = row["local_path"].as_str().unwrap_or("").replace('\\', "/");
            if physical.len() > 4096
                || !physical.starts_with(prefix)
                || physical
                    .split('/')
                    .any(|part| matches!(part, "" | "." | "..") || part.contains(':'))
            {
                return Err(invalid("Invalid media path in the Android Recovery case."));
            }
            if group(&physical).is_empty() {
                continue;
            }
            let sha256 = row["sha256"].as_str().unwrap_or("");
            if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(invalid(
                    "A collector media entry is missing a valid SHA-256.",
                ));
            }
            let logical = if file == TRASH {
                &row["remote_path"]
            } else {
                &row["original_path"]
            };
            result.entries.push(Entry {
                logical: logical.as_str().unwrap_or("").to_owned(),
                domain: String::new(),
                physical,
                collector: Some(Attribution {
                    provenance,
                    sha256: sha256.to_ascii_lowercase(),
                    size: if file == TRASH {
                        row["size"].as_u64()
                    } else {
                        row["encoded_size"].as_u64()
                    },
                    metadata: json!({
                        "source_report": file,
                        "record_id": if file == TRASH {&row["id"]} else {&row["candidate_id"]},
                        "media_id": row["media_id"],
                        "cache_path": row["cache_path"],
                        "cache_offset": row["cache_offset"],
                        "thumbdata_slot": row["thumbdata_slot"],
                        "upstream_classification": row["classification"],
                        "upstream_confidence": row["confidence"],
                    }),
                }),
            });
        }
    }
    Ok(Some(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn identifies_and_verifies_case_previews_and_trash_payloads() -> io::Result<()> {
        let input = tempfile::tempdir()?;
        let output = tempfile::tempdir()?;
        let root = input.path();
        for dir in [
            "metadata",
            "trash/metadata",
            "trash/files",
            "recovery/metadata",
            "recovery/previews",
        ] {
            fs::create_dir_all(root.join(dir))?;
        }
        let data = include_bytes!("../../desktop/assets/demo.png");
        let sha = hex::encode(Sha256::digest(data));
        let preview = "recovery/previews/fixture.png";
        let trash = "trash/files/retained.png";
        fs::write(root.join(preview), data)?;
        fs::write(root.join(trash), data)?;
        fs::write(
            root.join(SUMMARY),
            serde_json::to_vec(
                &json!({"application":"Android Recovery","case_id":"fixture","status":"completed"}),
            )?,
        )?;
        fs::write(
            root.join(TRASH),
            serde_json::to_vec(
                &json!({"records":[{"id":"t1","role":"payload","status":"captured","remote_path":"/sdcard/.Trash/retained.png","local_path":trash,"size":data.len(),"sha256":sha}]}),
            )?,
        )?;
        let rows = json!({"records":[{"candidate_id":"p1","original_path":"","cache_path":"thumbdata","local_path":preview,"sha256":sha,"encoded_size":data.len(),"classification":"orphan_mediastore_id"}]});
        fs::write(root.join(PREVIEWS), serde_json::to_vec(&rows)?)?;
        let recovered =
            crate::phone_media::recover_backup_media(root, output.path(), |_, _, _| {})?;
        assert_eq!(recovered["platform"], "android_recovery_case");
        assert_eq!(recovered["unique"], 1);
        assert_eq!(recovered["observations"], 2);
        let report: Value =
            serde_json::from_slice(&fs::read(recovered["manifest"].as_str().unwrap())?)?;
        assert_eq!(report["items"][0]["provenance"], "collector_trash_payload");
        assert_eq!(report["items"][1]["provenance"], "collector_cached_preview");
        assert_eq!(report["items"][0]["saved"], report["items"][1]["saved"]);
        assert_eq!(report["items"][1]["sha256"], sha);
        assert_eq!(report["items"][1]["original_path"], "");
        assert_eq!(report["collector_reports"]["case_id"], "fixture");
        fs::write(root.join(preview), b"corrupt")?;
        assert!(
            crate::phone_media::recover_backup_media(root, output.path(), |_, _, _| {}).is_err()
        );
        assert_eq!(fs::read_dir(output.path())?.count(), 1);
        let mut unsafe_rows = rows;
        unsafe_rows["records"][0]["local_path"] = json!("recovery/previews/../../somewhere.png");
        fs::write(root.join(PREVIEWS), serde_json::to_vec(&unsafe_rows)?)?;
        assert!(load(root).is_err());
        Ok(())
    }
}
